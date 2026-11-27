import { cleanup } from "@testing-library/svelte";
import { afterEach } from "vitest";

// Vitest läuft ohne `globals`, daher räumt Testing Library nicht automatisch auf.
afterEach(() => cleanup());
