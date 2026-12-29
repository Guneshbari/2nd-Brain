import React from "react";
import ReactDOM from "react-dom/client";
import "./styles/shell.css";
import App from "./App";
import { logBoot, logBootStart } from "./lib/bootLog";

logBootStart();
logBoot("script");

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>
);
logBoot("react-mount");
