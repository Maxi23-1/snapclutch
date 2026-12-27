import { mount } from "svelte";
import "@fontsource-variable/sofia-sans/wght.css";
import "./app.css";
import App from "./App.svelte";
import { start } from "./lib/state.svelte";

start().then(() => mount(App, { target: document.getElementById("app")! }));
