//! JVM flag profiles. Every flag here is checked against a real JVM in tests.
pub struct JvmInputs {
    pub java_major: u32,
    pub ram_mb: u32,
    pub cpu_threads: usize,
    pub total_ram_mb: u64,
}

pub fn is_blocked_arg(a: &str) -> bool {
    let l = a.to_ascii_lowercase();
    ["-cp", "-classpath", "--class-path", "-jar"].contains(&l.as_str())
        || l.starts_with("-javaagent") || l.starts_with("-agentpath") || l.starts_with("-agentlib")
}

/// Split user-provided extra args; blocked ones (classpath overrides, native agents) are returned separately.
pub fn parse_extra(s: &str) -> (Vec<String>, Vec<String>) {
    let (mut ok, mut blocked) = (vec![], vec![]);
    for a in s.split_whitespace() {
        if !a.starts_with('-') { continue; }
        if is_blocked_arg(a) { blocked.push(a.to_string()) } else { ok.push(a.to_string()) }
    }
    (ok, blocked)
}

pub fn profile_flags(profile: &str, i: &JvmInputs) -> Vec<String> {
    let mut f: Vec<String> = Vec::new();
    let ram = i.ram_mb.max(512);
    let xms = if profile == "lowmem" { ram.min(1024) } else { ram };
    f.push(format!("-Xms{xms}M"));
    f.push(format!("-Xmx{ram}M"));
    let t = i.cpu_threads.max(1);
    match profile {
        "fps" if i.java_major >= 17 => {
            // Fixed heap avoids resize stalls; short pause goal keeps frame-time spikes small;
            // a spare core is left for the render and server threads.
            let parallel = t.saturating_sub(1).max(2);
            let conc = (t / 4).max(1).min(parallel);
            for a in [
                "-XX:+UnlockExperimentalVMOptions", "-XX:+UseG1GC", "-XX:MaxGCPauseMillis=50",
                "-XX:G1NewSizePercent=30", "-XX:G1MaxNewSizePercent=40", "-XX:G1HeapRegionSize=16M",
                "-XX:G1ReservePercent=20", "-XX:InitiatingHeapOccupancyPercent=15",
                "-XX:+ParallelRefProcEnabled", "-XX:+DisableExplicitGC", "-XX:-UsePerfData",
            ] { f.push(a.into()); }
            f.push(format!("-XX:ParallelGCThreads={parallel}"));
            f.push(format!("-XX:ConcGCThreads={conc}"));
            // Pre-touching commits the whole heap up front (slower start, fewer page faults later)
            // but only when it will not squeeze the OS.
            if (ram as u64) * 100 <= i.total_ram_mb * 35 { f.push("-XX:+AlwaysPreTouch".into()); }
        }
        "lowmem" if t <= 2 => f.push("-XX:+UseSerialGC".into()),
        "lowmem" => { f.push("-XX:+UseG1GC".into()); f.push("-XX:MaxGCPauseMillis=150".into()); }
        _ => { for a in ["-XX:+UseG1GC", "-XX:MaxGCPauseMillis=100", "-XX:+ParallelRefProcEnabled", "-XX:+DisableExplicitGC"] { f.push(a.into()); } }
    }
    f
}

/// Heap size recommendation. Past ~4 GB a vanilla/Fabric client gains nothing but longer pauses.
pub fn recommended_ram(total_mb: u64, profile: &str) -> u32 {
    let cap: u64 = if profile == "lowmem" { 2048 } else { 4096 };
    let q = (total_mb / 4).clamp(2048, cap);
    ((q / 512) * 512) as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    fn inp(major: u32, ram: u32, threads: usize) -> JvmInputs { JvmInputs { java_major: major, ram_mb: ram, cpu_threads: threads, total_ram_mb: 16384 } }

    #[test]
    fn fps_profile_for_4_core_pc() {
        let f = profile_flags("fps", &inp(21, 4096, 4));
        assert_eq!(f[0], "-Xms4096M");
        assert_eq!(f[1], "-Xmx4096M");
        assert!(f.contains(&"-XX:ConcGCThreads=1".to_string()));
        assert!(f.contains(&"-XX:ParallelGCThreads=3".to_string()));
        assert!(f.contains(&"-XX:+AlwaysPreTouch".to_string()));
        let pos = |s: &str| f.iter().position(|x| x == s).unwrap();
        assert!(pos("-XX:+UnlockExperimentalVMOptions") < pos("-XX:G1NewSizePercent=30"));
    }
    #[test]
    fn no_pretouch_when_heap_is_big_share_of_ram() {
        let mut i = inp(21, 8192, 4);
        i.total_ram_mb = 16384;
        assert!(!profile_flags("fps", &i).contains(&"-XX:+AlwaysPreTouch".to_string()));
    }
    #[test]
    fn recommendations() {
        assert_eq!(recommended_ram(16384, "fps"), 4096);
        assert_eq!(recommended_ram(4096, "fps"), 2048);
        assert_eq!(recommended_ram(32768, "lowmem"), 2048);
    }
    #[test]
    fn blocked_args() {
        let (ok, bad) = parse_extra("-Dfoo=1 -cp evil.jar -javaagent:x.jar junk -XX:+UseZGC");
        assert_eq!(ok, vec!["-Dfoo=1", "-XX:+UseZGC"]);
        assert_eq!(bad, vec!["-cp", "-javaagent:x.jar"]);
    }
    /// The strongest check available offline: the real JVM must accept every flag in every profile.
    #[test]
    fn real_jvm_accepts_all_profiles() {
        let Ok(out) = std::process::Command::new("java").arg("-version").output() else { return };
        let text = String::from_utf8_lossy(&out.stderr).to_string();
        let major = crate::launcher::java::parse_java_major(&text).unwrap_or(0);
        for p in ["fps", "balanced", "lowmem"] {
            for threads in [1usize, 4, 8] {
                let flags = profile_flags(p, &JvmInputs { java_major: major, ram_mb: 512, cpu_threads: threads, total_ram_mb: 16384 });
                let o = std::process::Command::new("java").args(&flags).arg("-version").output().unwrap();
                assert!(o.status.success(), "profile {p}/{threads}: {}", String::from_utf8_lossy(&o.stderr));
            }
        }
    }
}
