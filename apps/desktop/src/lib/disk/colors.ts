import type { Category } from "./types.ts";

/** A colour follows the kind of thing, on every map and list. */
export const CATEGORY_COLOR: Record<Category, string> = {
  apps: "var(--s1)", developer: "var(--s2)", video: "var(--s3)", photos: "var(--s4)", documents: "var(--s5)",
  caches: "var(--s7)", other: "var(--text-3)", system: "var(--text-3)",
};

/** The legend: `other` and `system` share a colour, so they share an entry. */
export const LEGEND: Category[] = ["apps", "developer", "video", "photos", "documents", "caches", "other"];
