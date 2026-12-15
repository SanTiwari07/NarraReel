import { useEffect, useRef, useState } from 'react'
import { api, watchJob } from '../api/client'
import type { FolderListing, ModelStorage } from '../api/types'
import { Button, Card, ProgressBar } from '../components/ui'
import { useSession } from '../state/session'

const gb = (n: number) => `${n.toFixed(1)} GB`

const baseName = (path: string) => path.split(/[\\/]/).filter(Boolean).pop() ?? path
const join = (folder: string, name: string) => {
  const sep = folder.includes('\\') ? '\\' : '/'
  return folder.replace(/[\\/]+$/, '') + sep + name
}

/** Folders on this computer, listed by the server: a system folder window would open behind the browser. */
function FolderBrowser({
  start,
  onUse,
  onCancel,
}: {
  start?: string
  onUse: (path: string) => void
  onCancel?: () => void
}) {
  const toast = useSession((s) => s.toast)
  const [listing, setListing] = useState<FolderListing | null>(null)
  const [target, setTarget] = useState('')
  const [failed, setFailed] = useState(false)

  const open = async (path: string | undefined, choose: string | null) => {
    try {
      const next = await api.folders(path)
      setListing(next)
      setTarget(choose ?? path ?? next.suggested)
    } catch (e) {
      // the list could not load (an older server, say): typing the path still works
      setFailed(true)
      toast('error', e instanceof Error ? e.message : 'Could not open that folder.')
    }
  }
  useEffect(() => {
    void open(start, null)
  }, [])

  if (!listing && !failed) return <p className="field__hint">Looking at the drives on this computer…</p>

  const place = (listing?.places ?? [])
    .filter((p) => target.toLowerCase().startsWith(p.path.toLowerCase()))
    .sort((a, b) => b.path.length - a.path.length)[0]
  // only what the listing shows for sure: a typed path elsewhere gets no claim either way
  const exists = !!listing && (target === listing.path || listing.folders.includes(target))
  const creates = !!listing && !exists && join(listing.path, baseName(target)) === target

  return (
    <form
      className="folder-browser"
      onSubmit={(e) => {
        e.preventDefault()
        if (target.trim()) onUse(target.trim())
      }}
    >
      <div className="field">
        <label className="field__label" htmlFor="model-folder">
          Keep NarraReel's files in
        </label>
        <input
          id="model-folder"
          className="input"
          value={target}
          placeholder="For example D:\NarraReel"
          onChange={(e) => setTarget(e.target.value)}
        />
        <span className="field__hint">
          {!listing && 'The folder list could not load. Type the full path of a folder instead. '}
          {exists && 'This folder already exists. '}
          {creates && 'NarraReel will create this folder. '}
          {place?.free_gb != null && `${gb(place.free_gb)} free on ${place.label}.`}
        </span>
      </div>

      {listing && (
        <>
          <div className="folder-places" role="group" aria-label="Drives">
            {listing.places.map((p) => (
              <button
                key={p.path}
                type="button"
                className={place?.path === p.path ? 'folder-place folder-place--on' : 'folder-place'}
                onClick={() => void open(p.path, join(p.path, 'NarraReel'))}
              >
                <strong>{p.label}</strong>
                {p.free_gb != null && <span>{gb(p.free_gb)} free</span>}
              </button>
            ))}
          </div>

          <div className="folder-list" role="group" aria-label={`Folders in ${listing.path}`}>
            <div className="folder-list__head">
              <code>{listing.path}</code>
              {listing.parent && (
                <button type="button" className="link-btn" onClick={() => void open(listing.parent!, listing.parent)}>
                  Up one folder
                </button>
              )}
            </div>
            {listing.folders.length === 0 && <p className="field__hint">No folders in here.</p>}
            {listing.folders.map((f) => (
              <button
                key={f}
                type="button"
                className={f === target ? 'folder-item folder-item--on' : 'folder-item'}
                onClick={() => void open(f, f)}
              >
                {baseName(f)}
              </button>
            ))}
            {listing.truncated && (
              <p className="field__hint">Showing the first 500 folders. Type the path above instead.</p>
            )}
          </div>
        </>
      )}

      <div className="row">
        <Button variant="primary" type="submit" disabled={!target.trim()}>
          Use this folder
        </Button>
        {onCancel && (
          <Button variant="text" onClick={onCancel}>
            Cancel
          </Button>
        )}
      </div>
    </form>
  )
}

/** Asks where NarraReel's files (multi-GB models, voices, videos) go, before they land on a full system drive. */
export function ModelFolder({ onAsking }: { onAsking?: (asking: boolean) => void }) {
  const toast = useSession((s) => s.toast)
  const [info, setInfo] = useState<ModelStorage | null>(null)
  const [open, setOpen] = useState(false)
  const [choosing, setChoosing] = useState(false)
  const [progress, setProgress] = useState<{
    fraction: number
    message: string
  } | null>(null)
  const stop = useRef<(() => void) | null>(null)

  const reload = () =>
    api
      .modelStorage()
      .then(setInfo)
      .catch(() => setInfo(null))
  useEffect(() => {
    void reload()
    return () => stop.current?.()
  }, [])

  const asking = !!info && !info.from_env && (!info.chosen || open)
  useEffect(() => {
    onAsking?.(asking)
  }, [asking, onAsking])

  if (!info || info.from_env) return null

  const use = async (path: string) => {
    try {
      const { task_id } = await api.setModelFolder(path)
      setProgress({ fraction: 0, message: 'Starting' })
      stop.current = watchJob(
        task_id,
        (e) => setProgress({ fraction: e.fraction, message: e.message }),
        async (status) => {
          setProgress(null)
          await reload()
          if (status.status !== 'done') {
            toast('error', status.error ?? 'The folder could not be changed.')
            return
          }
          setOpen(false)
          setChoosing(false)
          toast('success', `NarraReel's files now live in ${path}.`)
          const left = (status.result as { leftovers?: string[] } | null)?.leftovers ?? []
          if (left.length) {
            toast(
              'info',
              `The old copy in ${left[0]} is still in use, so it was not deleted. Delete it after restarting NarraReel.`,
            )
          }
        },
        () => {
          setProgress(null)
          toast('error', 'Lost connection to NarraReel while moving its files. Reload the page to see where they are.')
        },
        'tasks',
      )
    } catch (e) {
      toast('error', e instanceof Error ? e.message : 'That folder cannot be used.')
    }
  }

  const keep = async () => {
    try {
      setInfo(await api.keepModelFolder())
      toast('success', `NarraReel's files stay in ${info.path}.`)
    } catch (e) {
      toast('error', e instanceof Error ? e.message : 'Could not save your choice.')
    }
  }

  const downloaded = info.models_gb >= 0.1
  const tight = info.free_gb !== null && !downloaded && info.free_gb < info.needed_gb + 1

  const close = () => {
    setChoosing(false)
    setOpen(false)
  }

  const controls = progress ? (
    <div className="stack">
      <ProgressBar fraction={progress.fraction} label="Moving NarraReel's files" />
      <p className="field__hint">{progress.message}. Keep this window open.</p>
    </div>
  ) : choosing ? (
    <FolderBrowser
      start={info.chosen ? info.path : undefined}
      onUse={(path) => void use(path)}
      onCancel={info.chosen ? close : () => setChoosing(false)}
    />
  ) : (
    <div className="row">
      <Button variant="primary" onClick={() => setChoosing(true)}>
        {downloaded ? 'Move to another folder' : 'Choose a folder'}
      </Button>
      {info.chosen ? (
        <Button variant="text" onClick={close}>
          Cancel
        </Button>
      ) : (
        <Button variant="secondary" onClick={keep}>
          Keep it here
        </Button>
      )}
    </div>
  )

  if (!asking) {
    return (
      <div className="folder-row">
        <span className="folder-row__text">
          <span className="field__label">NarraReel folder</span>
          <code className="folder-path">{info.path}</code>
          <span className="field__hint">
            {downloaded ? `${gb(info.models_gb)} used` : 'Nothing downloaded yet'}
            {info.free_gb !== null && `, ${gb(info.free_gb)} free`}
          </span>
        </span>
        <Button
          variant="secondary"
          onClick={() => {
            setOpen(true)
            setChoosing(true)
          }}
        >
          Change
        </Button>
      </div>
    )
  }

  return (
    <Card className="stack" as="section">
      <h2 className="title">Where should NarraReel keep its files?</h2>
      <p className="muted">
        {downloaded
          ? `NarraReel's models, voices and videos take ${gb(info.models_gb)}. They are on this drive now. Keep them there, or move them to a drive with more room.`
          : `NarraReel downloads voice models (about ${gb(info.needed_gb)} if you use your own voice) and saves every video you make. Choose a folder on a drive with room before anything downloads.`}
      </p>
      <div className="folder-now">
        <code className="folder-path">{info.path}</code>
        {info.free_gb !== null && (
          <span className={tight ? 'field__hint field__hint--warn' : 'field__hint'}>
            {gb(info.free_gb)} free on this drive
            {tight ? '. That is not enough, so choose another drive.' : ''}
          </span>
        )}
      </div>
      {controls}
    </Card>
  )
}
