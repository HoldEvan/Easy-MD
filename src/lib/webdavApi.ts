import { invoke } from "@tauri-apps/api/core";

export interface WebDavConfig {
  endpoint: string;
  username: string;
  remote_dir: string;
  has_password: boolean;
}
export const getWebDavConfig = () => invoke<WebDavConfig>("webdav_get_config");
export const saveWebDavConfig = (config: WebDavConfig, password?: string) =>
  invoke<WebDavConfig>("webdav_save_config", { config, ...(password === undefined ? {} : { password }) });
export const testWebDav = () => invoke<{ message: string }>("webdav_test");
export const backupWebDav = (expectedRoot: string) => invoke<{ filename: string; bytes: number }>("webdav_backup", { expectedRoot });
