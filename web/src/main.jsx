import { createRoot } from "react-dom/client";
import { Theme } from "@astryxdesign/core/theme";
import { Heading } from "@astryxdesign/core/Heading";
import { Badge } from "@astryxdesign/core/Badge";
import { neutralTheme } from "@astryxdesign/theme-neutral/built";
import "./main.css";

// Shell only. Pages arrive with their own tickets; the server returns this page for every client route.
createRoot(document.getElementById("root")).render(
  <Theme theme={neutralTheme}>
    <Heading level={1}>Ferromancer</Heading>
    <Badge label="astryx" />
  </Theme>,
);
