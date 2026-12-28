import { open } from "@tauri-apps/plugin-dialog";

/** Native folder picker. Resolves to the chosen absolute path, or `null` if cancelled. */
export async function pickFolder(title: string, defaultPath?: string): Promise<string | null> {
  const result = await open({
    directory: true,
    multiple: false,
    title,
    ...(defaultPath ? { defaultPath } : {}),
  });
  return typeof result === "string" ? result : null;
}
