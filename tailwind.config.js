/** @type {import('tailwindcss').Config} */
export default {
  content: ["./index.html", "./src/**/*.{ts,tsx}"],
  theme: {
    extend: {
      colors: {
        ink: "#080808",
        panel: "#0e0e10",
        spider: { DEFAULT: "#E62429", dark: "#8f1519", crimson: "#5c0d10", glow: "#ff3b40" },
      },
      fontFamily: {
        display: ['"Rajdhani"', '"Segoe UI"', "system-ui", "sans-serif"],
        sans: ['"Inter"', '"Segoe UI"', "system-ui", "sans-serif"],
        mono: ['"JetBrains Mono"', "Consolas", "monospace"],
      },
    },
  },
  plugins: [],
};
