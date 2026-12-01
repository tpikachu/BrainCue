// The main window: first run, Home, the setup sheet and Settings (M2), as on
// the design canvas (docs/v3/design). One screen at a time; the URL hash
// mirrors it (#/home, #/setup/interview, #/settings) so a screen can be opened
// directly.
import { createContext, useCallback, useContext, useEffect, useRef, useState } from 'react';
import { errorText, invoke, listen, type LiveSession, type Profile, type SessionKind } from '../ipc';
import { onFileDrop, type Drop } from './files';
import { FirstRun } from './FirstRun';
import { Home } from './Home';
import { Settings } from './Settings';
import { Setup } from './Setup';

export type Screen =
  | { name: 'loading' }
  | { name: 'first-run' }
  | { name: 'home' }
  | { name: 'setup'; kind: SessionKind }
  | { name: 'settings' };

/** Where a drop goes: the current screen registers a handler. */
type DropHandler = ((d: Drop) => void) | null;
const DropContext = createContext<(h: DropHandler) => void>(() => {});

/** Screens call this to receive files dropped anywhere on the window. */
export function useDropTarget(handler: (d: Drop) => void) {
  const register = useContext(DropContext);
  const ref = useRef(handler);
  ref.current = handler;
  useEffect(() => {
    register((d) => ref.current(d));
    return () => register(null);
  }, [register]);
}

function fromHash(): Screen | null {
  const h = window.location.hash.replace(/^#\/?/, '');
  if (h === 'home') return { name: 'home' };
  if (h === 'settings') return { name: 'settings' };
  if (h === 'first-run') return { name: 'first-run' };
  const m = /^setup\/(interview|coding|meeting|assessment)$/.exec(h);
  if (m) return { name: 'setup', kind: m[1] as SessionKind };
  return null;
}

function toHash(s: Screen): string {
  switch (s.name) {
    case 'setup':
      return `#/setup/${s.kind}`;
    case 'loading':
      return '';
    default:
      return `#/${s.name}`;
  }
}

export function App() {
  const [screen, setScreen] = useState<Screen>({ name: 'loading' });
  const [profiles, setProfiles] = useState<Profile[]>([]);
  const [activeId, setActiveId] = useState<number | null>(null);
  const [live, setLive] = useState<LiveSession | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [dragging, setDragging] = useState(false);
  const dropHandler = useRef<DropHandler>(null);
  const [hasTarget, setHasTarget] = useState(false);

  const registerDrop = useCallback((h: DropHandler) => {
    dropHandler.current = h;
    setHasTarget(h != null);
  }, []);

  const go = useCallback((s: Screen) => {
    setScreen(s);
    const h = toHash(s);
    if (h && window.location.hash !== h) window.history.replaceState(null, '', h);
  }, []);

  useEffect(() => {
    invoke('app_info')
      .then((i) => {
        if (i.theme) document.documentElement.dataset.theme = i.theme;
      })
      .catch(() => {});
    invoke('boot')
      .then((b) => {
        setProfiles(b.profiles);
        setActiveId(b.active_profile);
        setLive(b.live);
        const wanted = fromHash();
        if (b.first_run) go({ name: 'first-run' });
        else go(wanted && wanted.name !== 'first-run' ? wanted : { name: 'home' });
      })
      .catch((e) => setError(errorText(e)));
    const subs = [
      listen('session://started', (l) => setLive(l)),
      listen('session://ended', () => {
        setLive(null);
        go({ name: 'home' });
      }),
      onFileDrop((d) => {
        if (d.kind === 'enter') setDragging(true);
        else if (d.kind === 'leave') setDragging(false);
        else {
          setDragging(false);
          dropHandler.current?.(d);
        }
      }),
    ];
    return () => {
      subs.forEach((p) => p.then((f) => f()).catch(() => {}));
    };
  }, [go]);

  const active = profiles.find((p) => p.id === activeId) ?? profiles[0] ?? null;

  const refreshProfiles = useCallback(async () => {
    const list = await invoke('profiles_list');
    setProfiles(list);
    return list;
  }, []);

  let body: JSX.Element | null = null;
  if (error) {
    body = (
      <div style={{ padding: 32 }} role="alert" className="error">
        BrainCue couldn’t start: {error}
      </div>
    );
  } else if (screen.name === 'first-run') {
    body = (
      <FirstRun
        onDone={(p) => {
          setProfiles([p]);
          setActiveId(p.id);
          go({ name: 'home' });
        }}
      />
    );
  } else if (screen.name !== 'loading' && active) {
    if (screen.name === 'home') {
      body = (
        <Home
          profiles={profiles}
          active={active}
          live={live}
          onSelect={async (id) => {
            await invoke('profile_select', { id });
            setActiveId(id);
          }}
          onProfilesChanged={refreshProfiles}
          onActiveChanged={setActiveId}
          onContinue={(kind) => go({ name: 'setup', kind })}
          onSettings={() => go({ name: 'settings' })}
          onEnd={async () => {
            await invoke('session_end');
          }}
        />
      );
    } else if (screen.name === 'setup') {
      body = (
        <Setup
          profile={active}
          kind={screen.kind}
          live={live}
          onBack={() => go({ name: 'home' })}
          onStarted={(l) => {
            setLive(l);
            go({ name: 'home' });
          }}
          onDocsChanged={refreshProfiles}
        />
      );
    } else if (screen.name === 'settings') {
      body = <Settings onClose={() => go({ name: 'home' })} />;
    }
  }

  return (
    <DropContext.Provider value={registerDrop}>
      <div className="app">{body}</div>
      {dragging && hasTarget && <div className="drop-hint">Drop to add</div>}
    </DropContext.Provider>
  );
}
