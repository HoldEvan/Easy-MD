<template>
  <div class="ribbon">
    <button
      v-for="b in topButtons"
      :key="b.name"
      class="rb-btn"
      :class="{ 'is-active': b.active }"
      :aria-pressed="b.name === 'theme' ? undefined : b.active"
      :title="b.title"
      @click="b.action"
    >
      <Icon :name="b.icon" :size="17" />
      <span class="rb-label">{{ b.label }}</span>
    </button>
    <div class="rb-spacer" />
    <button class="rb-btn" :title="t('rb.settingsTitle')" @click="ui.settingsOpen = true">
      <Icon name="settings" :size="17" />
      <span class="rb-label">{{ t('rb.settings') }}</span>
    </button>
  </div>
</template>

<script setup lang="ts">
import { computed } from "vue";
import Icon from "./Icon.vue";
import { useUiStore } from "../../stores/ui";
import { useSettingsStore } from "../../stores/settings";
import { useVaultStore } from "../../stores/vault";
import { t } from "../../i18n";

const ui = useUiStore();
const settings = useSettingsStore();
const vault = useVaultStore();

interface RibbonBtn {
  name: string;
  icon: string;
  label: string;
  title: string;
  action: () => void;
  active: boolean;
}

/** 图谱/日历为全屏独立视图：左侧栏不显示，点面板按钮时退回编辑器 */
const fullView = computed(() => ui.view === "graph" || ui.view === "calendar");

function showLeft(tab: "notes" | "jots" | "tags") {
  if (fullView.value || ui.view === "image") ui.view = "editor";
  ui.leftVisible = true;
  ui.leftTab = tab;
}

function toggleNotes() {
  if (!fullView.value && ui.leftVisible && ui.leftTab === "notes") {
    ui.leftVisible = false;
  } else {
    showLeft("notes");
  }
}

async function createJot() {
  const now = new Date();
  const pad = (n: number) => String(n).padStart(2, "0");
  const name = `小计-${now.getFullYear()}${pad(now.getMonth() + 1)}${pad(now.getDate())}-${pad(now.getHours())}${pad(now.getMinutes())}`;
  const dir = (settings.data.daily_dir || "jots").replace(/^\/+$|\/+$/g, "");
  await vault.newNote(dir || null, name, "");
  ui.view = "jot";
}

const topButtons = computed<RibbonBtn[]>(() => [
  { name: "notes", icon: "file-text", label: t("rb.notes"), title: t("rb.notesTitle"), action: toggleNotes, active: !fullView.value && ui.leftVisible && ui.leftTab === "notes" },
  { name: "jots", icon: "pencil", label: t("rb.jot"), title: t("rb.jotListTitle"), action: () => showLeft("jots"), active: !fullView.value && ui.leftVisible && ui.leftTab === "jots" },
  { name: "tags", icon: "tag", label: t("rb.tags"), title: t("rb.tagsTitle"), action: () => showLeft("tags"), active: !fullView.value && ui.leftVisible && ui.leftTab === "tags" },
  { name: "graph", icon: "share-2", label: t("rb.graph"), title: t("rb.graphTitle"), action: () => { ui.view = "graph"; }, active: ui.view === "graph" },
  { name: "calendar", icon: "calendar-days", label: t("rb.calendar"), title: t("rb.calendarTitle"), action: () => { ui.view = "calendar"; }, active: ui.view === "calendar" },
  {
    name: "theme",
    icon: settings.data.theme === "dark" ? "sun" : "moon",
    label: settings.data.theme === "dark" ? t("rb.light") : t("rb.dark"),
    title: settings.data.theme === "dark" ? t("rb.lightTitle") : t("rb.darkTitle"),
    action: () => settings.toggleTheme(),
    active: false,
  },
]);
</script>

<style scoped>
.ribbon { width: var(--ribbon-width); background: var(--background-secondary); border-right: 1px solid var(--background-modifier-border); display: flex; flex-direction: column; align-items: stretch; padding: 8px 0; gap: 2px; flex-shrink: 0; overflow-y: auto; }
.rb-btn { position: relative; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 4px; min-height: 48px; margin: 0 6px; padding: 7px 2px 6px; border-radius: var(--radius-m); color: var(--text-muted); transition: background var(--anim-fast), color var(--anim-fast); }
.rb-btn::before { content: ""; position: absolute; left: -6px; top: 12px; bottom: 12px; width: 3px; border-radius: var(--radius-s); background: var(--interactive-accent); opacity: 0; transition: opacity var(--anim-fast); }
.rb-btn:hover { background: var(--background-modifier-hover); color: var(--text-normal); }
.rb-btn.is-active { background: color-mix(in srgb, var(--interactive-accent) 12%, transparent); color: var(--text-accent); }
.rb-btn.is-active::before { opacity: 1; }
.rb-btn.is-active:hover { background: var(--interactive-accent-hover-alt); color: var(--text-accent-hover); }
.rb-btn:focus-visible { outline: 2px solid var(--interactive-accent); outline-offset: -2px; }
.rb-btn:active { background: var(--background-modifier-active-hover); }
.rb-btn.is-active:active { background: var(--interactive-accent-hover-alt); }
.rb-label { font-size: 11px; line-height: 1; letter-spacing: 0.02em; }
.rb-btn.is-active .rb-label { font-weight: 600; }
.rb-spacer { flex: 1; min-height: 12px; }
</style>
