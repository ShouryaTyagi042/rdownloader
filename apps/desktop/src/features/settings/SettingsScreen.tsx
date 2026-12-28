import { ScreenHeader } from "@/components/ScreenHeader";
import { Separator } from "@/components/ui/separator";

import { AutomationPanel } from "@/features/automation/AutomationPanel";

import { AboutPanel } from "./AboutPanel";
import { EngineSettingsForm } from "./EngineSettingsForm";
import { LibrarySettingsForm } from "./LibrarySettingsForm";
import { PlaylistDefaultsForm } from "./PlaylistDefaultsForm";

export function SettingsScreen() {
  return (
    <>
      <ScreenHeader
        title="Settings"
        description="Download engine, rules and automation, playlists, library and app information."
      />
      <div className="space-y-6 px-8 pb-8">
        <Separator />
        <section aria-labelledby="engine-heading" className="space-y-3">
          <h2 id="engine-heading" className="text-sm font-medium">
            Download engine
          </h2>
          <EngineSettingsForm />
        </section>
        <Separator />
        <section aria-labelledby="automation-heading" className="space-y-3">
          <h2 id="automation-heading" className="text-sm font-medium">
            Rules and automation
          </h2>
          <AutomationPanel />
        </section>
        <Separator />
        <section aria-labelledby="playlist-heading" className="space-y-3">
          <h2 id="playlist-heading" className="text-sm font-medium">
            Playlists
          </h2>
          <PlaylistDefaultsForm />
        </section>
        <Separator />
        <section aria-labelledby="library-heading" className="space-y-3">
          <h2 id="library-heading" className="text-sm font-medium">
            Library
          </h2>
          <LibrarySettingsForm />
        </section>
        <Separator />
        <AboutPanel />
      </div>
    </>
  );
}
