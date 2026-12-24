import { mount } from "svelte";
import "./app.css";
import Compact from "./Compact.svelte";

document.body.classList.add("compact");
export default mount(Compact, { target: document.getElementById("app")! });
