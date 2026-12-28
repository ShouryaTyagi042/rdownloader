import { LibraryBig } from "lucide-react";

import { EmptyState } from "@/components/EmptyState";
import { ScreenHeader } from "@/components/ScreenHeader";

export function LibraryScreen() {
  return (
    <>
      <ScreenHeader title="Library" description="Downloaded media, organised by type." />
      <EmptyState
        icon={LibraryBig}
        title="Your library is empty"
        description="Finished downloads are indexed here with metadata and thumbnails from Phase 6."
      />
    </>
  );
}
