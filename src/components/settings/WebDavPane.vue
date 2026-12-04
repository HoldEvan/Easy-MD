<template>
  <div class="backup-pane">
    <p class="backup-tip">{{ t('backup.scope') }}</p>
    <p v-if="loading" role="status">{{ t('backup.loading') }}</p>
    <button v-if="!loading && !config" class="emd-btn" @click="load">{{ t('backup.retry') }}</button>
    <form v-if="config" @submit.prevent="run('save')">
      <fieldset :disabled="busy">
        <div class="backup-row"><label for="dav-endpoint">{{ t('backup.endpoint') }}</label><input id="dav-endpoint" v-model="config.endpoint" type="url" required placeholder="https://dav.example.com/remote.php/dav/files/user/" @input="clearFeedback" /></div>
        <div class="backup-row"><label for="dav-user">{{ t('backup.username') }}</label><input id="dav-user" v-model="config.username" autocomplete="off" @input="clearFeedback" /></div>
        <div class="backup-row"><label for="dav-password">{{ t('backup.password') }}</label><input id="dav-password" v-model="password" type="password" autocomplete="new-password" :disabled="removePassword" :placeholder="config.has_password ? t('backup.passwordSaved') : ''" @input="clearFeedback" /></div>
        <label v-if="config.has_password" class="backup-check"><input v-model="removePassword" type="checkbox" @change="clearFeedback" />{{ t('backup.removePassword') }}</label>
        <p class="backup-tip">{{ t('backup.passwordHint') }}</p>
        <div class="backup-row"><label for="dav-folder">{{ t('backup.directory') }}</label><input id="dav-folder" v-model="config.remote_dir" placeholder="EasyMD" @input="clearFeedback" /></div>
        <p v-if="config.endpoint.trim().toLowerCase().startsWith('http:')" class="backup-warning">{{ t('backup.http') }}</p>
        <div class="backup-actions">
          <button class="emd-btn" type="submit">{{ t('backup.save') }}</button>
          <button class="emd-btn" type="button" @click="run('test')">{{ t('backup.test') }}</button>
          <button class="emd-btn" type="button" :disabled="!vault.opened" @click="run('backup')">{{ t('backup.run') }}</button>
        </div>
        <p class="backup-tip">{{ t('backup.testHint') }}</p>
      </fieldset>
    </form>
    <p v-if="busy" role="status">{{ t('backup.busy') }}</p>
    <p v-if="status" role="status">{{ t(status) }}</p>
    <p v-if="result" role="status" class="backup-result">{{ tf('backup.complete', { name: result.filename, bytes: result.bytes }) }}</p>
    <p v-if="error" role="alert" class="backup-error">{{ tf('backup.failed', { error: errorText }) }}</p>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref } from 'vue';
import { t, tf } from '../../i18n';
import { useVaultStore } from '../../stores/vault';
import { useEditorStore } from '../../stores/editor';
import { getWebDavConfig, saveWebDavConfig, testWebDav, backupWebDav, type WebDavConfig } from '../../lib/webdavApi';
const vault = useVaultStore();
const editor = useEditorStore();
const config = ref<WebDavConfig | null>(null);
const password = ref('');
const removePassword = ref(false);
const loading = ref(true);
const working = ref(false);
const busy = computed(() => loading.value || working.value);
const status = ref('');
const error = ref('');
const result = ref<{ filename: string; bytes: number } | null>(null);
const errorText = computed(() => t(`backup.error.${error.value}`) === `backup.error.${error.value}` ? error.value : t(`backup.error.${error.value}`));
function clearFeedback() { status.value = ''; error.value = ''; result.value = null; }
async function load() {
  loading.value = true;
  clearFeedback();
  try { config.value = await getWebDavConfig(); }
  catch (e) { error.value = String(e); }
  finally { loading.value = false; }
}
async function run(action: 'save' | 'test' | 'backup') {
  if (!config.value || busy.value) return;
  clearFeedback();
  working.value = true;
  const expectedRoot = vault.root;
  try {
    if (action === 'backup' && !vault.opened) throw new Error(t('backup.noVault'));
    config.value = await saveWebDavConfig(config.value, removePassword.value ? '' : password.value || undefined);
    password.value = '';
    removePassword.value = false;
    if (action === 'test') { await testWebDav(); status.value = 'backup.tested'; }
    else if (action === 'backup') {
      if (!vault.opened || vault.root !== expectedRoot) throw 'no_vault';
      await editor.save();
      result.value = await backupWebDav(expectedRoot);
    } else status.value = 'backup.saved';
  } catch (e) { error.value = String(e); }
  finally { working.value = false; }
}
onMounted(load);
</script>

<style scoped>
.backup-pane { min-width: 0; }
.backup-pane fieldset { border: 0; margin: 0; padding: 0; min-width: 0; }
.backup-row { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin: 14px 0; }
.backup-row label { flex: 0 0 132px; color: var(--text-normal); }
.backup-row input { flex: 1; min-width: 140px; max-width: 100%; height: var(--input-height); box-sizing: border-box; background: var(--background-primary); border: 1px solid var(--background-modifier-border); border-radius: var(--radius-s); padding: 0 8px; color: var(--text-normal); }
.backup-row input:focus { border-color: var(--interactive-accent); outline: none; }
.backup-tip { color: var(--text-muted); font-size: 12px; line-height: 1.6; }
.backup-check, .backup-actions { display: flex; align-items: center; flex-wrap: wrap; gap: 8px; }
.backup-actions { margin-top: 18px; }
.backup-error, .backup-warning { color: var(--text-error); overflow-wrap: anywhere; }
.backup-result { overflow-wrap: anywhere; }
</style>
