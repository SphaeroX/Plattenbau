import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig } from "vitest/config";

// UI-Tests liegen verbindlich unter tests/ui/ (siehe docs/testing.md).
export default defineConfig({
  plugins: [svelte()],
  resolve: { conditions: ["browser"] },
  test: {
    include: ["tests/ui/**/*.{test,spec}.ts"],
    environment: "jsdom",
    setupFiles: ["tests/ui/setup.ts"],
  },
});
