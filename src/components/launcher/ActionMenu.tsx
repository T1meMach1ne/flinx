import { AnimatePresence, motion } from "motion/react";
import type { ContextAction, UnifiedItem } from "./types";

export interface ContextMenuState {
  item: UnifiedItem;
  x: number;
  y: number;
  origin: string;
  activeActionIdx: number;
}

interface ActionMenuProps {
  menuState: ContextMenuState | null;
  menuActions: ContextAction[];
  onHoverAction: (idx: number) => void;
  onSelectAction: (action: ContextAction) => void;
}

export function ActionMenu({
  menuState,
  menuActions,
  onHoverAction,
  onSelectAction,
}: ActionMenuProps) {
  return (
    <AnimatePresence>
      {menuState && menuActions.length > 0 && (
        <motion.div
          key={`${menuState.item.id}-${menuState.x}-${menuState.y}`}
          initial={{ opacity: 0, scale: 0.92, filter: "blur(6px)" }}
          animate={{ opacity: 1, scale: 1, filter: "blur(0px)" }}
          exit={{ opacity: 0, scale: 0.94, filter: "blur(4px)", pointerEvents: "none" }}
          transition={{ type: "spring", bounce: 0, duration: 0.22 }}
          style={{ left: menuState.x, top: menuState.y, transformOrigin: menuState.origin }}
          onClick={(e) => e.stopPropagation()}
          className="flinx-glass-popover fixed z-50 w-[244px] max-h-[calc(100vh-24px)] overflow-y-auto rounded-xl p-1.5"
        >
          {menuActions.map((act, idx) => {
            const Icon = act.icon;
            const active = idx === menuState.activeActionIdx;
            return (
              <button
                key={act.id}
                onMouseEnter={() => onHoverAction(idx)}
                onClick={() => onSelectAction(act)}
                className={`flinx-pressable flex w-full items-center justify-between gap-2 rounded-lg px-2.5 py-1.5 text-left text-xs ${
                  active
                    ? act.danger
                      ? "bg-red-500/20 text-red-200"
                      : "bg-amber-500/18 text-amber-100"
                    : act.danger
                    ? "text-red-300/90 hover:bg-red-500/15"
                    : "text-zinc-200 hover:bg-white/8"
                }`}
              >
                <span className="flex items-center gap-2 truncate">
                  <Icon className="h-3.5 w-3.5 shrink-0 opacity-80" />
                  <span className="truncate">{act.label}</span>
                </span>
                {act.shortcut && (
                  <span className="shrink-0 font-mono text-xs text-zinc-400">
                    {act.shortcut}
                  </span>
                )}
              </button>
            );
          })}
        </motion.div>
      )}
    </AnimatePresence>
  );
}
