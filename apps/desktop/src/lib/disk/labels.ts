// Words and colours for the things on the map, shared by every way of drawing it.

import { t } from "../stores/i18n.svelte.ts";
import { fmt } from "../stores/fmt.svelte.ts";
import { CATEGORY_COLOR } from "./colors.ts";
import type { Entry, MapNode } from "./types.ts";

export function nodeName(node: { kind: MapNode["kind"]; name: string; items?: number }): string {
  if (node.kind === "small") return t("disk.small", { n: fmt.num(Number(node.name) || node.items || 0) });
  if (node.kind === "unaccounted") return t("disk.unaccounted");
  return node.name;
}

export function entryNote(e: Entry): string {
  if (e.denied) return t("disk.note.denied");
  if (e.dataless) return t("disk.note.cloud");
  if (e.cloned) return t("disk.note.cloned");
  if (e.kind === "folder") return t(e.items === 1 ? "disk.note.item" : "disk.note.items", { n: fmt.num(e.items) });
  return t(`disk.cat.${e.category === "system" ? "other" : e.category}`);
}

const HUES = ["var(--s1)", "var(--s2)", "var(--s3)", "var(--s4)", "var(--s5)", "var(--s7)", "var(--s8)", "var(--s6)"];

export type ColorMode = "kind" | "folder";

/** A colour for every piece: by what it is, or by which part of the opened folder it belongs to. */
export function colors(root: MapNode, mode: ColorMode): Map<MapNode, string> {
  const out = new Map<MapNode, string>();
  const walk = (node: MapNode, hue: string | null) => {
    out.set(node, node.kind === "small" || node.kind === "unaccounted" ? "var(--text-3)" : (hue ?? CATEGORY_COLOR[node.category]));
    node.children.forEach((c) => walk(c, hue));
  };
  root.children.forEach((c, i) => walk(c, mode === "folder" ? HUES[i % HUES.length] : null));
  return out;
}
