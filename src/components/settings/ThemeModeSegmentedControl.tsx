import React from "react";
import { Monitor, Moon, Sun } from "lucide-react";
import { switchThemeWithTransition, type ThemeMode } from "@/hooks/useTheme";
import { useTranslation } from "@/hooks/useTranslation";
import { cn } from "@/lib/utils";

interface ThemeModeSegmentedControlProps {
  value?: ThemeMode;
  onChange: (theme: ThemeMode) => void;
  className?: string;
}

const THEME_OPTIONS = [
  {
    value: "system" as const,
    icon: Monitor,
    activeIconClass: "text-primary dark:text-blue-400",
    titleKey: "settings.general.themeSystem",
    zhLabel: "系统",
    enLabel: "System",
  },
  {
    value: "light" as const,
    icon: Sun,
    activeIconClass: "text-amber-500",
    titleKey: "settings.general.themeLight",
    zhLabel: "浅色",
    enLabel: "Light",
  },
  {
    value: "dark" as const,
    icon: Moon,
    activeIconClass: "text-purple-500 dark:text-purple-400",
    titleKey: "settings.general.themeDark",
    zhLabel: "深色",
    enLabel: "Dark",
  },
] as const;

export const ThemeModeSegmentedControl: React.FC<ThemeModeSegmentedControlProps> = ({
  value = "system",
  onChange,
  className,
}) => {
  const { t, resolvedLanguage } = useTranslation();
  const isZh = resolvedLanguage === "zh";
  const resolvedIndex = THEME_OPTIONS.findIndex((option) => option.value === value);
  const activeIndex = resolvedIndex >= 0 ? resolvedIndex : 0;

  return (
    <div
      role="radiogroup"
      aria-label={t("settings.general.theme")}
      className={cn(
        "relative inline-grid shrink-0 grid-cols-3 items-center rounded-xl border border-black/5 bg-black/5 p-1 dark:border-white/5 dark:bg-white/5",
        className
      )}
    >
      <span
        aria-hidden="true"
        style={{
          transform: `translateX(${activeIndex * 100}%)`,
          transitionTimingFunction: "cubic-bezier(0.23, 1, 0.32, 1)",
        }}
        className="pointer-events-none absolute inset-y-1 left-1 w-[calc((100%-0.5rem)/3)] rounded-lg border border-black/5 bg-background shadow-sm transition-transform duration-200 motion-reduce:transition-none dark:border-white/10"
      />

      {THEME_OPTIONS.map((option) => {
        const Icon = option.icon;
        const isActive = THEME_OPTIONS[activeIndex].value === option.value;
        const label = isZh ? option.zhLabel : option.enLabel;

        return (
          <button
            key={option.value}
            type="button"
            role="radio"
            aria-checked={isActive}
            onClick={(e) => {
              const rect = e.currentTarget.getBoundingClientRect();
              const x = rect.left + rect.width / 2;
              const y = rect.top + rect.height / 2;
              switchThemeWithTransition(option.value, x, y, () => onChange(option.value));
            }}
            className={cn(
              "relative z-10 flex cursor-pointer select-none items-center justify-center gap-1.5 whitespace-nowrap rounded-lg px-3 py-1.5 text-xs transition-colors duration-150 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/40",
              isActive
                ? "text-foreground"
                : "text-muted-foreground hover:bg-black/5 hover:text-foreground dark:hover:bg-white/5"
            )}
            title={t(option.titleKey)}
          >
            <Icon
              size={13}
              className={cn(
                "shrink-0 transition-colors duration-150",
                isActive ? option.activeIconClass : ""
              )}
            />
            <span className="inline-grid place-items-center">
              <span aria-hidden="true" className="invisible col-start-1 row-start-1 font-semibold">
                {label}
              </span>
              <span className={cn("col-start-1 row-start-1", isActive ? "font-semibold" : "font-medium")}>
                {label}
              </span>
            </span>
          </button>
        );
      })}
    </div>
  );
};
