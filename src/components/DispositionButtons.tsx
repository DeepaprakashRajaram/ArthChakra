import { memo, useEffect, useState } from "react";
import { Button, cx } from "../ui";
import type { MuleScoreRecord } from "../types/arthchakra";

export type Disposition = "APPROVED_FREEZE" | "HOLD_WATCH" | "DISMISSED_LEGITIMATE";

const OPTIONS: Array<{ value: Disposition; label: string }> = [
  { value: "APPROVED_FREEZE", label: "Approve freeze" },
  { value: "HOLD_WATCH", label: "Hold" },
  { value: "DISMISSED_LEGITIMATE", label: "Dismiss" },
];

interface Props {
  accountId: string;
  current: MuleScoreRecord["io_disposition"];
  onDispose: (accountId: string, d: Disposition) => Promise<void> | void;
  fill?: boolean;
}

/** Approving a freeze is the one consequential action: it needs a second, explicit click. */
export const DispositionButtons = memo(function DispositionButtons({ accountId, current, onDispose, fill }: Props) {
  const [armed, setArmed] = useState(false);

  useEffect(() => {
    if (!armed) return;
    const t = setTimeout(() => setArmed(false), 4000);
    return () => clearTimeout(t);
  }, [armed]);

  return (
    <div role="group" aria-label={`Decision for ${accountId}`} className={cx("flex items-center gap-1.5", fill && "w-full")}>
      {OPTIONS.map((o) => {
        const selected = current === o.value;
        const isFreeze = o.value === "APPROVED_FREEZE";
        const confirming = isFreeze && armed && !selected;
        return (
          <Button
            key={o.value}
            size="sm"
            aria-pressed={selected}
            variant={confirming ? "danger" : selected ? "primary" : "secondary"}
            className={cx(fill && "flex-1", selected && isFreeze && "!bg-critical !text-canvas")}
            onBlur={() => isFreeze && setArmed(false)}
            onClick={(e) => {
              e.stopPropagation();
              if (isFreeze && !selected && !armed) {
                setArmed(true);
                return;
              }
              setArmed(false);
              onDispose(accountId, o.value);
            }}
          >
            {confirming ? "Confirm freeze" : o.label}
          </Button>
        );
      })}
    </div>
  );
});
