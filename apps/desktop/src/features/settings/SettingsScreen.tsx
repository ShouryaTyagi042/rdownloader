import { ScreenHeader } from "@/components/ScreenHeader";
import { Separator } from "@/components/ui/separator";

import { AboutPanel } from "./AboutPanel";
import { EngineSettingsForm } from "./EngineSettingsForm";

export function SettingsScreen() {
  return (
    <>
      <ScreenHeader title="Settings" description="Download engine and app information." />
      <div className="space-y-6 px-8 pb-8">
        <Separator />
        <section aria-labelledby="engine-heading" className="space-y-3">
          <h2 id="engine-heading" className="text-sm font-medium">
            Download engine
          </h2>
          <EngineSettingsForm />
        </section>
        <Separator />
        <AboutPanel />
      </div>
    </>
  );
}
