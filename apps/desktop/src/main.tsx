import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./app/App";
import "./styles.css";
// The Timetables area's own chrome, extending the tokens above rather than restating them.
import "./timetables.css";
// The printed page. Carried here with the other two rather than imported by `PrintView.tsx`,
// which is the convention in this file — and it means the `@page` rules and the per-scope
// modifiers are in the production bundle whether or not a screen is currently rendering the
// print view. It deliberately does **not** read the tokens above: those have a dark-mode
// variant, and a timetable printed in dark mode would be a sheet of near-black paper.
import "./app/print/print.css";

const root = document.getElementById("root");
if (!root) throw new Error("#root is missing from index.html");

createRoot(root).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
