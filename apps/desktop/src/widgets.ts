import { mount } from "svelte";
import "./app.css";
import Widgets from "./Widgets.svelte";

document.body.classList.add("widgets");
export default mount(Widgets, { target: document.getElementById("app")! });
