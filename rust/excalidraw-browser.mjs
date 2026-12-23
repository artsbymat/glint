// GLINT_BROWSER selects an engine. Use GLINT_BROWSER_PATH for a local Chrome or Edge binary.
import {chromium, firefox, webkit} from "playwright"

export const engine = process.env.GLINT_BROWSER || "chromium"
export function launch() {
  const type = {chromium, firefox, webkit, chrome:chromium, msedge:chromium}[engine]
  if (!type?.launch) throw Error("Unknown GLINT_BROWSER: " + engine)
  const executablePath = process.env.GLINT_BROWSER_PATH
  const channel = engine === "chrome" || engine === "msedge" ? engine : undefined
  return type.launch(executablePath ? {executablePath} : {channel})
}
