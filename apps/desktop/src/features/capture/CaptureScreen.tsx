import { Radar } from "lucide-react";

import { EmptyState } from "@/components/EmptyState";
import { ScreenHeader } from "@/components/ScreenHeader";

export function CaptureScreen() {
  return (
    <>
      <ScreenHeader
        title="Media Capture"
        description="Media detected in Chrome and links you paste for extraction."
      />
      <EmptyState
        icon={Radar}
        title="Nothing captured"
        description="Browser capture arrives with the Chrome extension in Phase 3, and media extraction in Phase 4."
      />
    </>
  );
}
