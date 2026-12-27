import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";
import { viteSingleFile } from "vite-plugin-singlefile";

export default defineConfig({
  plugins: [react({ babel: { plugins: ["babel-plugin-react-compiler"] } }), viteSingleFile()],
  // OBS 30 ships Chromium 103.
  build: { target: "chrome103", modulePreload: false },
});
