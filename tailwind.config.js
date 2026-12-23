/** @type {import('tailwindcss').Config} */
export default {
  content: ["./index.html", "./src/**/*.{js,ts,jsx,tsx}"],
  theme: {
    extend: {
      colors: {
        canvas: "#0B0B0F",
        surface: {
          DEFAULT: "#14141B",
          elevated: "#1C1C26",
          hover: "#22222E",
        },
        accent: "rgb(var(--accent-rgb) / <alpha-value>)",
      },
      fontFamily: {
        sans: [
          "-apple-system",
          "BlinkMacSystemFont",
          '"SF Pro Display"',
          '"SF Pro Text"',
          "Inter",
          "system-ui",
          "sans-serif",
        ],
      },
      borderColor: {
        subtle: "rgba(255, 255, 255, 0.06)",
        glass: "rgba(255, 255, 255, 0.10)",
      },
    },
  },
  plugins: [],
};
