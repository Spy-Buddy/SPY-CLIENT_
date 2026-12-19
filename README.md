# SPY CLIENT

Rust + Tauri 2 Minecraft launcher with a Spider-Man-inspired UI. Original artwork only.

## Run on your PC (Windows 11)
1. Install Rust (https://rustup.rs), Node.js 20+, and the "Desktop development with C++" Build Tools. WebView2 ships with Windows 11.
2. `npm install`
3. `npm run tauri dev`   (first Rust build takes a few minutes)
4. `npm run tauri build` creates the installer at `src-tauri/target/release/bundle/nsis/`.

No local toolchain? Push to GitHub and run the "Build SPY CLIENT (Windows installer)" workflow; download the `.exe` from the run's artifacts.

## Status
- Stage 1: app shell, theme, dashboard, Mojang version list, SQLite settings.
- Stage 2: install and launch vanilla, FPS tooling (JVM profiles, options.txt preset, GPU preference).
- Stage 3: Microsoft sign-in, Fabric/Quilt/Forge/NeoForge install and launch, animated dashboard.
- Next: mod manager (import .jar, enable/disable, dependency checks), then the in-game HUD (needs a Fabric mod).

## Microsoft sign-in setup
1. portal.azure.com > App registrations > New registration > "Personal Microsoft accounts only".
2. Authentication > enable "Allow public client flows". Copy the Application (client) ID.
3. Mojang must approve the app registration before Minecraft accepts its logins (Minecraft Wiki: "Microsoft authentication").
4. Paste the ID in Settings > Account and sign in.
