import { createApp } from "vue";
import App from "./App.vue";
import QuickSearch from "./components/QuickSearch.vue";
import "./styles/tokens.css";
import "./styles/main.css";

const isQuickWindow = new URLSearchParams(window.location.search).get("quick") === "1";
createApp(isQuickWindow ? QuickSearch : App).mount("#app");
