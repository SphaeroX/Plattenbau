import { defineConfig } from "vitest/config";

// UI-Tests liegen verbindlich unter tests/ui/ (siehe docs/testing.md).
export default defineConfig({
  test: {
    include: ["tests/ui/**/*.{test,spec}.ts"],
    environment: "node",
  },
});
