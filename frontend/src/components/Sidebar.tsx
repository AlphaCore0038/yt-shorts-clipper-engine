import { Dispatch, SetStateAction } from 'react';

type View = 'library' | 'create' | 'ingest' | 'queue' | 'job-detail';

export function Sidebar({ view, setView }: { view: View; setView: Dispatch<SetStateAction<View>> }) {
  const libraryClass = `w-full flex items-center gap-3 px-4 py-3 rounded-lg text-sm font-medium transition-colors ${
    view === 'library'
      ? 'bg-accent-purple/10 text-accent-purple border border-accent-purple/30'
      : 'text-text-secondary hover:text-text-primary hover:bg-elevated'
  }`;
  const createClass = `w-full flex items-center gap-3 px-4 py-3 rounded-lg text-sm font-medium transition-colors ${
    view === 'create'
      ? 'bg-accent-purple/10 text-accent-purple border border-accent-purple/30'
      : 'text-text-secondary hover:text-text-primary hover:bg-elevated'
  }`;
  const ingestClass = `w-full flex items-center gap-3 px-4 py-3 rounded-lg text-sm font-medium transition-colors ${
    view === 'ingest'
      ? 'bg-accent-purple/10 text-accent-purple border border-accent-purple/30'
      : 'text-text-secondary hover:text-text-primary hover:bg-elevated'
  }`;
  const queueClass = `w-full flex items-center gap-3 px-4 py-3 rounded-lg text-sm font-medium transition-colors ${
    view === 'queue'
      ? 'bg-accent-purple/10 text-accent-purple border border-accent-purple/30'
      : 'text-text-secondary hover:text-text-primary hover:bg-elevated'
  }`;

  return (
    <aside className="w-64 border-r border-border-subtle bg-bg-panel flex flex-col shrink-0">
      <div className="h-16 flex items-center pl-6 pr-4">
        <div className="w-8 h-8 rounded bg-gradient-to-br from-accent-purple to-accent-pink flex items-center justify-center text-xs font-bold text-white shadow-lg shadow-purple-500/20">
          C
        </div>
        <span className="ml-3 font-bold tracking-tight">Clipper</span>
      </div>
      <nav className="flex-1 px-4 py-4 space-y-1">
        <button
          onClick={() => setView('library')}
          className={libraryClass}
        >
          <span className="w-5 h-5">★</span>
          Library
        </button>
        <button
          onClick={() => setView('create')}
          className={createClass}
        >
          <span className="w-5 h-5">✐</span>
          New Project
        </button>
        <button
          onClick={() => setView('ingest')}
          className={ingestClass}
        >
          <span className="w-5 h-5">📥</span>
          Ingest Media
        </button>
        <button
          onClick={() => setView('queue')}
          className={queueClass}
        >
          <span className="w-5 h-5">⚙</span>
          Processing Queue
        </button>
      </nav>
      <div className="p-4 border-t border-border-subtle">
        <div className="text-xs font-semibold text-text-muted uppercase tracking-wider mb-3">System</div>
        <button className="w-full flex items-center gap-3 px-4 py-2 rounded-lg text-sm text-text-secondary hover:text-text-primary hover:bg-elevated transition-colors">
          <span className="w-5 h-5">⚙</span>
          Settings
        </button>
        <button className="w-full flex items-center gap-3 px-4 py-2 rounded-lg text-sm text-text-secondary hover:text-text-primary hover:bg-elevated transition-colors">
          <span className="w-5 h-5">📄</span>
          Diagnostics
        </button>
      </div>
    </aside>
  );
}
