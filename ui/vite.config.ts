import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  server: {
    port: Number(process.env.PORT ?? 5190),
    strictPort: true,
    fs: { allow: [".."] },
    // Lets the mock's worker answer for the whole page.
    headers: { "Service-Worker-Allowed": "/" },
  },
  build: { target: "es2022", modulePreload: false },
});
