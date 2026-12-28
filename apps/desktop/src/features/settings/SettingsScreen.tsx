import { ScreenHeader } from "@/components/ScreenHeader";
import { Separator } from "@/components/ui/separator";

import { AboutPanel } from "./AboutPanel";

export function SettingsScreen() {
  return (
    <>
      <ScreenHeader
        title="Settings"
        description="Download, engine and startup preferences arrive with the Phase 1 engine."
      />
      <div className="space-y-6 px-8 pb-8">
        <Separator />
        <AboutPanel />
      </div>
    </>
  );
}
