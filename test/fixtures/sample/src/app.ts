import { helper } from "./util";

// TODO: report items that were skipped
export function run(items: string[]): number {
  let total = 0;
  for (const item of items) {
    if (item.length > 3 && item !== "skip") {
      total += helper(item);
    }
  }
  return total > 10 ? total : 0;
}
