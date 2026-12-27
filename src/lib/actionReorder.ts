export type DropPosition = "top" | "bottom";

/**
 * 根据拖拽源 ID、目标 ID 和上下落点计算新顺序；
 * 顺序未变化或参数无效时返回 null，避免触发无意义的持久化提交。
 */
export function reorderItemsById<T extends { id: string }>(
  items: readonly T[],
  sourceId: string,
  targetId: string,
  position: DropPosition
): T[] | null {
  if (!sourceId || !targetId || sourceId === targetId) {
    return null;
  }

  const srcIndex = items.findIndex((item) => item.id === sourceId);
  const dstIndex = items.findIndex((item) => item.id === targetId);
  if (srcIndex === -1 || dstIndex === -1) {
    return null;
  }

  const insertIndex =
    position === "bottom"
      ? srcIndex < dstIndex
        ? dstIndex
        : dstIndex + 1
      : srcIndex < dstIndex
      ? dstIndex - 1
      : dstIndex;

  const clampedIndex = Math.max(0, Math.min(insertIndex, items.length - 1));
  if (clampedIndex === srcIndex) {
    return null;
  }

  const next = [...items];
  const [moved] = next.splice(srcIndex, 1);
  next.splice(clampedIndex, 0, moved);
  return next;
}
