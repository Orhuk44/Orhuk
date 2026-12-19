import { mount } from "svelte";
import "./app.css";
import App from "./App.svelte";
import { startTranslator } from "./lib/i18n.js";

// Thème choisi sur cet appareil (sombre par défaut), appliqué avant le premier affichage.
if (localStorage.getItem("theme") === "clair") document.documentElement.dataset.theme = "clair";

const app = mount(App, { target: document.getElementById("app") });
startTranslator();
export default app;
