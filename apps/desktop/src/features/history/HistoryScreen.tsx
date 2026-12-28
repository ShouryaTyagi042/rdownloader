import { History } from "lucide-react";

import { EmptyState } from "@/components/EmptyState";
import { ScreenHeader } from "@/components/ScreenHeader";

export function HistoryScreen() {
  return (
    <>
      <ScreenHeader title="History" description="Every download and what happened to it." />
      <EmptyState
        icon={History}
        title="No history yet"
        description="A record of each download's lifecycle starts with Phase 1."
      />
    </>
  );
}
