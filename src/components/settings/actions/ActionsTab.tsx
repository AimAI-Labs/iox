import React, { useState, useRef } from "react";
import { ChevronsUpDown } from "lucide-react";
import { ActionConfig, ProviderConfig, GeneralConfig } from "@/types/config";
import { Button } from "@/components/ui";
import { useTranslation } from "@/hooks/useTranslation";
import { DropPosition, reorderItemsById } from "@/lib/actionReorder";
import { BubbleLivePreview } from "./BubbleLivePreview";
import { ActionPresetMenu } from "./ActionPresetMenu";
import { ActionCardItem } from "./ActionCardItem";

export interface ActionsTabProps {
  actions: ActionConfig[];
  providers: ProviderConfig[];
  general?: GeneralConfig;
  onUpdateGeneral?: (updated: Partial<GeneralConfig>) => void;
  onAddAction: (preset?: Partial<ActionConfig> & { defaultIdPrefix?: string }) => void;
  onUpdateAction: (id: string, updated: Partial<ActionConfig>) => void;
  onRemoveAction: (id: string) => void;
  onReorderActions: (newActions: ActionConfig[]) => void;
}

export const ActionsTab: React.FC<ActionsTabProps> = ({
  actions,
  providers,
  general,
  onUpdateGeneral,
  onAddAction,
  onUpdateAction,
  onRemoveAction,
  onReorderActions,
}) => {
  const { t, resolvedLanguage } = useTranslation();
  const isZh = resolvedLanguage === 'zh';

  const [collapsedIds, setCollapsedIds] = useState<Set<string>>(
    () => new Set(actions.map((a) => a.id))
  );
  const [draggedId, setDraggedId] = useState<string | null>(null);
  const [dragOverId, setDragOverId] = useState<string | null>(null);
  const [dropPosition, setDropPosition] = useState<DropPosition | null>(null);
  const [showPresetMenu, setShowPresetMenu] = useState(false);

  // 同步持有当前拖拽状态引用，防止高频 dragOver/drop 事件中的闭包问题
  const draggingIdRef = useRef<string | null>(null);
  const dragOverIdRef = useRef<string | null>(null);
  const dropPositionRef = useRef<DropPosition | null>(null);

  const allCollapsed =
    actions.length > 0 && actions.every((a) => collapsedIds.has(a.id));

  // 切换单个卡片折叠/展开
  const toggleCollapse = (id: string) => {
    setCollapsedIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) {
        next.delete(id);
      } else {
        next.add(id);
      }
      return next;
    });
  };

  // 全部折叠 / 全部展开
  const toggleAllCollapse = () => {
    if (allCollapsed) {
      setCollapsedIds(new Set());
    } else {
      setCollapsedIds(new Set(actions.map((a) => a.id)));
    }
  };

  const clearDragTarget = () => {
    dragOverIdRef.current = null;
    dropPositionRef.current = null;
    setDragOverId(null);
    setDropPosition(null);
  };

  // 拖拽开始（手柄与卡片头部空白区共用）
  const handleDragStart = (e: React.DragEvent, actionId: string) => {
    draggingIdRef.current = actionId;
    setDraggedId(actionId);
    e.dataTransfer.effectAllowed = "move";
    e.dataTransfer.setData("text/plain", actionId);
  };

  // 拖拽悬停：实时计算上半部/下半部插入线
  const handleDragOver = (e: React.DragEvent, actionId: string) => {
    if (draggingIdRef.current === null) return;
    e.preventDefault();
    e.dataTransfer.dropEffect = "move";

    if (draggingIdRef.current === actionId) {
      if (dragOverIdRef.current !== null || dropPositionRef.current !== null) {
        clearDragTarget();
      }
      return;
    }

    const rect = e.currentTarget.getBoundingClientRect();
    const mouseY = e.clientY;
    const threshold = rect.top + rect.height / 2;
    const position: DropPosition = mouseY < threshold ? "top" : "bottom";

    if (dragOverIdRef.current !== actionId || dropPositionRef.current !== position) {
      dragOverIdRef.current = actionId;
      dropPositionRef.current = position;
      setDragOverId(actionId);
      setDropPosition(position);
    }
  };

  // 列表容器接管缝隙处的 dragOver，防止穿过卡片间隙时闪烁禁止图标
  const handleListDragOver = (e: React.DragEvent) => {
    if (draggingIdRef.current === null) return;
    e.preventDefault();
    e.dataTransfer.dropEffect = "move";
  };

  // 仅当指针离开整个动作列表容器时清空插入指示线
  const handleListDragLeave = (e: React.DragEvent) => {
    const related = e.relatedTarget as Node | null;
    if (related && (e.currentTarget as HTMLElement).contains(related)) {
      return;
    }
    clearDragTarget();
  };

  // 拖拽结束
  const handleDragEnd = () => {
    draggingIdRef.current = null;
    dragOverIdRef.current = null;
    dropPositionRef.current = null;
    setDraggedId(null);
    setDragOverId(null);
    setDropPosition(null);
  };

  const commitReorder = (srcId: string, targetActionId: string, pos: DropPosition) => {
    const newActions = reorderItemsById(actions, srcId, targetActionId, pos);
    if (newActions) {
      onReorderActions(newActions);
    }
  };

  // 卡片上直接松手放置
  const handleDrop = (e: React.DragEvent, targetActionId: string) => {
    e.preventDefault();
    e.stopPropagation();
    const srcId = draggingIdRef.current || e.dataTransfer.getData("text/plain");
    const pos = dropPositionRef.current || "bottom";

    if (srcId) {
      commitReorder(srcId, targetActionId, pos);
    }

    handleDragEnd();
  };

  // 卡片间隙处松手时，按当前显示的插入指示线落位
  const handleListDrop = (e: React.DragEvent) => {
    if (draggingIdRef.current === null) return;
    e.preventDefault();
    const srcId = draggingIdRef.current || e.dataTransfer.getData("text/plain");
    const targetId = dragOverIdRef.current;
    const pos = dropPositionRef.current;

    if (srcId && targetId && pos) {
      commitReorder(srcId, targetId, pos);
    }

    handleDragEnd();
  };

  return (
    <div className="flex flex-col h-full overflow-hidden space-y-3">
      {/* 顶部标题栏与添加按钮 */}
      <div className="flex items-center justify-between pb-1 border-b border-border/30 shrink-0">
        <div>
          <h2 className="text-sm font-semibold tracking-tight text-foreground">
            {t('settings.actions.title')} ({actions.length})
          </h2>
          <p className="text-[11px] text-muted-foreground mt-0.5">
            {isZh
              ? "配置悬浮气泡中的 AI 动作、Web 官网直达与快捷复制，支持拖拽手柄或卡片空白处自由排序"
              : "Configure AI card actions, Web AI hub links, and copy tools in bubble bar; drag handle or card blank area to reorder"}
          </p>
        </div>

        <div className="flex items-center gap-1.5">
          {actions.length > 1 && (
            <Button
              onClick={toggleAllCollapse}
              size="sm"
              variant="outline"
              className="gap-1 text-xs px-2 h-8 border-border/80 hover:border-primary/50 cursor-pointer"
              title={allCollapsed ? (isZh ? "展开所有动作卡片" : "Expand All") : (isZh ? "折叠所有动作卡片" : "Collapse All")}
            >
              <ChevronsUpDown size={12} />
              <span>{allCollapsed ? (isZh ? "全部展开" : "Expand All") : (isZh ? "全部折叠" : "Collapse All")}</span>
            </Button>
          )}

          <ActionPresetMenu
            isOpen={showPresetMenu}
            onToggle={() => setShowPresetMenu((prev) => !prev)}
            onClose={() => setShowPresetMenu(false)}
            onSelectPreset={onAddAction}
          />
        </div>
      </div>

      {/* 顶部气泡条动态交互预览展台 */}
      <div className="shrink-0">
        <BubbleLivePreview
          actions={actions}
          general={general}
          onUpdateGeneral={onUpdateGeneral}
          onReorderActions={onReorderActions}
        />
      </div>

      {/* 动作卡片列表区 */}
      <div
        onDragOver={handleListDragOver}
        onDragLeave={handleListDragLeave}
        onDrop={handleListDrop}
        className="flex-1 overflow-y-auto space-y-2.5 pr-1 no-scrollbar"
      >
        {actions.map((action, index) => (
          <ActionCardItem
            key={action.id}
            action={action}
            index={index}
            providers={providers}
            isCollapsed={collapsedIds.has(action.id)}
            isDragging={draggedId === action.id}
            isDragOver={dragOverId === action.id}
            dropPosition={dragOverId === action.id ? dropPosition : null}
            onToggleCollapse={() => toggleCollapse(action.id)}
            onUpdate={(updated) => onUpdateAction(action.id, updated)}
            onRemove={() => onRemoveAction(action.id)}
            onDragStart={(e) => handleDragStart(e, action.id)}
            onDragOver={(e) => handleDragOver(e, action.id)}
            onDragEnd={handleDragEnd}
            onDrop={(e) => handleDrop(e, action.id)}
          />
        ))}
      </div>
    </div>
  );
};
