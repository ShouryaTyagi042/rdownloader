import type { MediaExtractionResult } from "@rdownloader/shared";
import {
  AlertCircle,
  AlertTriangle,
  CheckCircle2,
  Download,
  ListVideo,
  Loader2,
  Pause,
  Search,
} from "lucide-react";
import { useId, useState, type SubmitEvent } from "react";

import { ScreenHeader } from "@/components/ScreenHeader";
import { Button } from "@/components/ui/button";
import { formatDuration } from "@/lib/format";
import { cn } from "@/lib/utils";
import { useCaptureStore } from "@/stores/capture-store";
import { useNavigationStore } from "@/stores/navigation-store";

import {
  AUDIO_OPTIONS,
  REASON_HINT,
  hasAudio,
  qualityOptions,
  splitSubtitles,
} from "./capture-model";

export function CaptureScreen() {
  const extraction = useCaptureStore((s) => s.extraction);
  const health = useCaptureStore((s) => s.health);
  const fetchMedia = useCaptureStore((s) => s.fetch);
  const [url, setUrl] = useState(extraction.status === "idle" ? "" : extraction.url);
  const inputId = useId();
  const loading = extraction.status === "loading";

  function submit(event: SubmitEvent<HTMLFormElement>) {
    event.preventDefault();
    void fetchMedia(url);
  }

  return (
    <>
      <ScreenHeader
        title="Media Capture"
        description="Paste a link to a video or audio page. Nothing downloads until you pick a format."
      />
      <div className="space-y-5 px-8 pb-8">
        {health?.state === "unavailable" ? (
          <p
            role="alert"
            className="flex items-start gap-2 rounded-md bg-destructive/10 px-3 py-2 text-sm text-destructive"
          >
            <AlertTriangle aria-hidden className="mt-0.5 size-4 shrink-0" />
            Media extraction is unavailable: {health.reason}
          </p>
        ) : null}

        <form aria-label="Fetch media" onSubmit={submit} className="flex gap-2">
          <label htmlFor={inputId} className="sr-only">
            Media page URL
          </label>
          <input
            id={inputId}
            type="url"
            required
            placeholder="https://…"
            value={url}
            onChange={(e) => {
              setUrl(e.target.value);
            }}
            className="h-9 min-w-0 flex-1 rounded-md border bg-background px-3 text-sm outline-none placeholder:text-muted-foreground/60 focus-visible:border-primary"
          />
          <Button type="submit" disabled={loading || url.trim() === ""}>
            {loading ? <Loader2 className="animate-spin" /> : <Search />}
            Fetch
          </Button>
        </form>

        {extraction.status === "idle" ? (
          <p className="text-sm text-muted-foreground">
            Works with direct media links and the sites yt-dlp supports. You can also send a page
            from the browser extension. Protected (DRM) and sign-in-only media aren’t downloaded.
          </p>
        ) : null}

        {loading ? (
          <p role="status" className="flex items-center gap-2 text-sm text-muted-foreground">
            <Loader2 aria-hidden className="size-4 animate-spin" />
            Reading the page…
          </p>
        ) : null}

        {extraction.status === "error" ? (
          <div role="alert" className="space-y-1 rounded-md bg-destructive/10 px-4 py-3 text-sm">
            <p className="flex items-start gap-2 text-destructive">
              <AlertCircle aria-hidden className="mt-0.5 size-4 shrink-0" />
              <span className="selectable">{extraction.error.message}</span>
            </p>
            {extraction.error.reason && REASON_HINT[extraction.error.reason] ? (
              <p className="pl-6 text-muted-foreground">{REASON_HINT[extraction.error.reason]}</p>
            ) : null}
          </div>
        ) : null}

        {extraction.status === "ready" ? (
          extraction.result.playlist ? (
            <Playlist
              result={extraction.result}
              onOpen={(u) => {
                setUrl(u);
                void fetchMedia(u);
              }}
            />
          ) : (
            <MediaChoice result={extraction.result} />
          )
        ) : null}
      </div>
    </>
  );
}

function Preview({ result }: { result: MediaExtractionResult }) {
  const facts = [
    result.uploader,
    result.duration !== null ? formatDuration(result.duration) : null,
    result.extractor,
  ].filter(Boolean);
  return (
    <div className="flex gap-4">
      {result.thumbnail ? (
        <img
          src={result.thumbnail}
          alt=""
          className="h-24 w-40 shrink-0 rounded-md bg-muted object-cover"
          referrerPolicy="no-referrer"
        />
      ) : null}
      <div className="min-w-0 space-y-1">
        <h2 className="selectable text-base font-medium">{result.title}</h2>
        <p className="text-sm text-muted-foreground">{facts.join(" · ")}</p>
      </div>
    </div>
  );
}

function MediaChoice({ result }: { result: MediaExtractionResult }) {
  const { mode, quality, audio, subtitles, submitting, submitError, added } = useCaptureStore();
  const { setMode, setQuality, setAudio, toggleSubtitle, download } = useCaptureStore.getState();
  const goToDownloads = () => {
    useNavigationStore.getState().setView("downloads");
  };
  const options = qualityOptions(result);
  const audioAvailable = hasAudio(result);
  const { uploaded, automatic } = splitSubtitles(result.subtitles);
  const groupId = useId();

  return (
    <section aria-label="Choose what to download" className="space-y-5">
      <Preview result={result} />

      <div role="radiogroup" aria-label="Download type" className="flex gap-1">
        {(["video", "audio"] as const).map((m) => (
          <button
            key={m}
            type="button"
            role="radio"
            aria-checked={mode === m}
            disabled={m === "audio" && !audioAvailable}
            onClick={() => {
              setMode(m);
            }}
            className={cn(
              "h-8 rounded-md px-3 text-sm transition-colors disabled:opacity-40",
              mode === m
                ? "bg-accent text-accent-foreground"
                : "text-muted-foreground hover:bg-accent/50",
            )}
          >
            {m === "video" ? "Video" : "Audio only"}
          </button>
        ))}
      </div>

      <fieldset className="space-y-1">
        <legend className="mb-2 text-xs font-medium text-muted-foreground">
          {mode === "video" ? "Quality" : "Audio format"}
        </legend>
        {(mode === "video"
          ? options.map((o) => ({ key: o.key, label: o.label, detail: o.detail }))
          : AUDIO_OPTIONS
        ).map((o) => {
          const checked = mode === "video" ? quality === o.key : audio === o.key;
          return (
            <label
              key={o.key}
              className={cn(
                "flex cursor-pointer items-center gap-3 rounded-md px-3 py-2 text-sm transition-colors",
                checked ? "bg-primary/10" : "hover:bg-accent/40",
              )}
            >
              <input
                type="radio"
                name={`${groupId}-${mode}`}
                checked={checked}
                className="accent-[var(--color-primary)]"
                onChange={() => {
                  if (mode === "video") setQuality(o.key);
                  else setAudio(o.key as typeof audio);
                }}
              />
              <span className="w-28 font-medium">{o.label}</span>
              <span className="text-muted-foreground">{o.detail}</span>
            </label>
          );
        })}
      </fieldset>

      {result.subtitles.length > 0 ? (
        <fieldset className="space-y-2">
          <legend className="mb-1 text-xs font-medium text-muted-foreground">
            Subtitles (saved next to the file)
          </legend>
          <div className="flex flex-wrap gap-x-4 gap-y-1">
            {uploaded.map((t) => (
              <SubtitleBox
                key={t.language}
                language={t.language}
                label={t.name ?? t.language}
                checked={subtitles.includes(t.language)}
                onToggle={toggleSubtitle}
              />
            ))}
          </div>
          {automatic.length > 0 ? (
            <details>
              <summary className="cursor-pointer text-xs text-muted-foreground">
                Auto-generated ({automatic.length})
              </summary>
              <div className="mt-2 flex max-h-40 flex-wrap gap-x-4 gap-y-1 overflow-y-auto">
                {automatic.map((t) => (
                  <SubtitleBox
                    key={`auto-${t.language}`}
                    language={t.language}
                    label={`${t.name ?? t.language} (auto)`}
                    checked={subtitles.includes(t.language)}
                    onToggle={toggleSubtitle}
                  />
                ))}
              </div>
            </details>
          ) : null}
        </fieldset>
      ) : null}

      {submitError ? (
        <p role="alert" className="selectable text-sm text-destructive">
          {submitError}
        </p>
      ) : null}
      {added ? (
        <p role="status" className="flex items-center gap-2 text-sm">
          <CheckCircle2 aria-hidden className="size-4 text-primary" />
          Added “{added}” to Downloads.
          <button
            type="button"
            className="text-primary underline-offset-2 hover:underline"
            onClick={goToDownloads}
          >
            View
          </button>
        </p>
      ) : null}

      <div className="flex gap-2">
        <Button disabled={submitting} onClick={() => void download("queue")}>
          {submitting ? <Loader2 className="animate-spin" /> : <Download />}
          Download
        </Button>
        <Button variant="ghost" disabled={submitting} onClick={() => void download("paused")}>
          <Pause />
          Add paused
        </Button>
      </div>
    </section>
  );
}

function SubtitleBox({
  language,
  label,
  checked,
  onToggle,
}: {
  language: string;
  label: string;
  checked: boolean;
  onToggle: (l: string) => void;
}) {
  return (
    <label className="flex items-center gap-2 text-sm">
      <input
        type="checkbox"
        className="accent-[var(--color-primary)]"
        checked={checked}
        onChange={() => {
          onToggle(language);
        }}
      />
      {label}
    </label>
  );
}

function Playlist({
  result,
  onOpen,
}: {
  result: MediaExtractionResult;
  onOpen: (url: string) => void;
}) {
  const playlist = result.playlist;
  if (!playlist) return null;
  return (
    <section aria-label="Playlist" className="space-y-3">
      <Preview result={result} />
      <p className="flex items-center gap-2 text-sm text-muted-foreground">
        <ListVideo aria-hidden className="size-4" />
        Playlist · {playlist.count} items. Open an item to choose its format. Downloading a whole
        playlist comes in the next version.
      </p>
      <ol className="divide-y divide-border/60 rounded-md border">
        {playlist.entries.map((entry, index) => (
          <li key={entry.id} className="flex items-center gap-3 px-3 py-2 text-sm">
            <span className="w-6 text-right text-muted-foreground tabular-nums">{index + 1}</span>
            <span className="min-w-0 flex-1 truncate">{entry.title ?? entry.url}</span>
            {entry.duration !== null ? (
              <span className="text-muted-foreground tabular-nums">
                {formatDuration(entry.duration)}
              </span>
            ) : null}
            <Button
              variant="ghost"
              size="sm"
              aria-label={`Open ${entry.title ?? entry.url}`}
              onClick={() => {
                onOpen(entry.url);
              }}
            >
              Open
            </Button>
          </li>
        ))}
      </ol>
    </section>
  );
}
