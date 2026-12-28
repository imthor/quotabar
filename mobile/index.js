import { AppRegistry } from "react-native";
import { registerRootComponent } from "expo";
import App from "./App";
import { refreshClosed } from "./refresh";
AppRegistry.registerHeadlessTask("refresh", () => refreshClosed);
registerRootComponent(App);
