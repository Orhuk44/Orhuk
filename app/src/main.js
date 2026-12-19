import { mount } from "svelte";
import "./app.css";
import App from "./App.svelte";

// Thème choisi sur cet appareil (sombre par défaut), appliqué avant le premier affichage.
if (localStorage.getItem("theme") === "clair") document.documentElement.dataset.theme = "clair";

export default mount(App, { target: document.getElementById("app") });
