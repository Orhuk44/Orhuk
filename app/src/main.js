import { mount } from "svelte";
import "./app.css";
import App from "./App.svelte";
import Mini from "./lib/Mini.svelte";
import { startTranslator } from "./lib/i18n.js";
import { applyAppearance } from "./lib/appearance.js";

// Apparence choisie sur cet appareil (sombre par défaut), appliquée avant le premier affichage.
applyAppearance();

// La mini-fenêtre de la zone de notification charge la même page avec #mini.
const isMini = location.hash === "#mini";
if (isMini) document.documentElement.classList.add("mini");
const app = mount(isMini ? Mini : App, { target: document.getElementById("app") });
startTranslator();
export default app;
