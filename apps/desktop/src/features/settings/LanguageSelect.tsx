import { useId } from "react";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectItemText,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import type { SegmentOption } from "@/components/Segments";

/**
 * DESIGN.md 11.7 "Language" from five languages on: a select of width 240 instead of segments. Its
 * own chunk, loaded only then, so the start bundle does not take in the select.
 */
export default function LanguageSelect({
  value,
  options,
  onChange,
  labelledBy,
}: {
  value: string;
  options: SegmentOption<string>[];
  onChange: (value: string) => void;
  /** The id of the section title. */
  labelledBy: string;
}) {
  const triggerId = useId();
  return (
    <Select<string>
      items={options}
      value={value}
      onValueChange={(v) => {
        if (typeof v === "string") onChange(v);
      }}
    >
      <SelectTrigger id={triggerId} aria-labelledby={`${labelledBy} ${triggerId}`} className="w-60">
        <SelectValue />
      </SelectTrigger>
      <SelectContent>
        {options.map((o) => (
          <SelectItem key={o.value} value={o.value}>
            <SelectItemText className="min-w-0 truncate">{o.label}</SelectItemText>
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  );
}
