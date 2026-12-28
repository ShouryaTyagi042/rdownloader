import { Download } from "lucide-react";

import { EmptyState } from "@/components/EmptyState";
import { ScreenHeader } from "@/components/ScreenHeader";

export function DownloadsScreen() {
  return (
    <>
      <ScreenHeader title="Downloads" description="Active, queued and finished downloads." />
      <EmptyState
        icon={Download}
        title="No downloads yet"
        description="Direct HTTP and HTTPS downloads through the aria2 engine arrive in Phase 1."
      />
    </>
  );
}
