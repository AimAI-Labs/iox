import type { WebMenuDockEdge } from '@/lib/webChromeClient';

export const BAR_LONG = 128;
export const BAR_THICKNESS = 20;
export const BAR_BEVEL = 16;

type Point = [number, number];

const fmt = (value: number) => Number(value.toFixed(2));

/**
 * 在规范 top 坐标系（宽 = long、高 = thick，贴边侧 y = 0）下生成圆角等腰梯形：
 * - fillPath：闭合图形，贴边侧平直贴合窗口边缘，内侧两角使用二次贝塞尔圆角。
 * - strokePath：仅描两条斜边与内底边，并内缩 0.5px 避免 1px 描边被裁切。
 */
export function buildTrapezoidPaths(
  edge: WebMenuDockEdge,
  width: number,
  height: number,
): { fillPath: string; strokePath: string } {
  const safeW = Math.max(1, Number.isFinite(width) ? width : 1);
  const safeH = Math.max(1, Number.isFinite(height) ? height : 1);
  const horizontal = edge === 'top' || edge === 'bottom';
  const long = horizontal ? safeW : safeH;
  const thick = horizontal ? safeH : safeW;

  const map = (u: number, v: number): Point => {
    switch (edge) {
      case 'top': return [u, v];
      case 'bottom': return [u, safeH - v];
      case 'left': return [v, u];
      case 'right': return [safeW - v, u];
    }
  };
  const pt = (u: number, v: number) => {
    const [x, y] = map(u, v);
    return `${fmt(x)} ${fmt(y)}`;
  };

  const bevel = Math.min(BAR_BEVEL, Math.max(0, (long - 2) / 2));
  const slant = Math.hypot(bevel, thick) || 1;
  const radius = Math.min(6, thick * 0.35, bevel * 0.55);
  const innerSpan = Math.max(0, long - bevel * 2);
  // 保证拐角切线在极小尺寸下不交叉
  const t = Math.min(radius, innerSpan / 2, slant / 2);
  const ux = bevel / slant;
  const uy = thick / slant;

  // 左侧内拐角 (bevel, thick) 与右侧内拐角 (long - bevel, thick)
  const leftSlopeEnd: Point = [bevel - ux * t, thick - uy * t];
  const leftBaseStart: Point = [bevel + t, thick];
  const rightBaseEnd: Point = [long - bevel - t, thick];
  const rightSlopeStart: Point = [long - bevel + ux * t, thick - uy * t];

  const fillPath = [
    `M ${pt(0, 0)}`,
    `L ${pt(long, 0)}`,
    `L ${pt(rightSlopeStart[0], rightSlopeStart[1])}`,
    `Q ${pt(long - bevel, thick)} ${pt(rightBaseEnd[0], rightBaseEnd[1])}`,
    `L ${pt(leftBaseStart[0], leftBaseStart[1])}`,
    `Q ${pt(bevel, thick)} ${pt(leftSlopeEnd[0], leftSlopeEnd[1])}`,
    'Z',
  ].join(' ');

  const inset = Math.min(0.5, thick / 4);
  const sThick = Math.max(0.5, thick - inset);
  const sLeftX = bevel;
  const sRightX = long - bevel;
  const sBevel = Math.min(bevel, Math.max(0, (long - 2) / 2));
  const sSlant = Math.hypot(sBevel, sThick) || 1;
  const sOffset = inset * (sSlant / Math.max(0.5, sThick));
  const startU = Math.min(long / 2, sOffset);
  const endU = Math.max(long / 2, long - sOffset);
  const sRad = Math.min(Math.max(0, radius - inset), sThick * 0.35, Math.max(0, (sRightX - sLeftX) / 2));
  const sUx = sBevel / sSlant;
  const sUy = sThick / sSlant;

  const sLeftCornerU = Math.min(long / 2, sLeftX + inset * (1 - sUx) / Math.max(0.2, sUy));
  const sRightCornerU = Math.max(long / 2, sRightX - inset * (1 - sUx) / Math.max(0.2, sUy));
  const st = Math.min(sRad, Math.max(0, (sRightCornerU - sLeftCornerU) / 2), sSlant / 2);

  const sLeftSlopeEnd: Point = [sLeftCornerU - sUx * st, sThick - sUy * st];
  const sLeftBaseStart: Point = [sLeftCornerU + st, sThick];
  const sRightBaseEnd: Point = [sRightCornerU - st, sThick];
  const sRightSlopeStart: Point = [sRightCornerU + sUx * st, sThick - sUy * st];

  const strokePath = [
    `M ${pt(endU, 0)}`,
    `L ${pt(sRightSlopeStart[0], sRightSlopeStart[1])}`,
    `Q ${pt(sRightCornerU, sThick)} ${pt(sRightBaseEnd[0], sRightBaseEnd[1])}`,
    `L ${pt(sLeftBaseStart[0], sLeftBaseStart[1])}`,
    `Q ${pt(sLeftCornerU, sThick)} ${pt(sLeftSlopeEnd[0], sLeftSlopeEnd[1])}`,
    `L ${pt(startU, 0)}`,
  ].join(' ');

  return { fillPath, strokePath };
}
