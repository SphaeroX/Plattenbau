import { mount } from "svelte";

import "@fontsource/inter/400.css";
import "@fontsource/inter/500.css";
import "@fontsource/inter/600.css";
import "@fontsource/space-grotesk/600.css";
import "@fontsource/space-grotesk/700.css";
import "@fontsource/jetbrains-mono/400.css";
import "@fontsource/jetbrains-mono/500.css";
import "./lib/styles/tokens.css";
import App from "./App.svelte";

const target = document.getElementById("app");
if (!target) throw new Error("#app fehlt in index.html");

export default mount(App, { target });
