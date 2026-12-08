import { useState } from 'react';
import { Sidebar } from './components/Sidebar';
import { ProjectLibrary } from './pages/ProjectLibrary';
import { CreateProject } from './pages/CreateProject';
import { SourceIngestion } from './pages/SourceIngestion';
import { JobQueue } from './pages/JobQueue';
import { JobDetail } from './pages/JobDetail';

type View = 'library' | 'create' | 'ingest' | 'queue' | 'job-detail';

export default function App() {
  const [view, setView] = useState<View>('library');
  const [jobId, setJobId] = useState<string | null>(null);

  return (
    <div className="flex h-screen overflow-hidden bg-bg-dark">
      <Sidebar view={view} setView={setView} />
      <div className="flex-1 flex flex-col overflow-hidden">
        <header className="h-16 border-b border-border-subtle bg-bg-panel/80 backdrop-blur flex items-center justify-between px-6">
          <div className="flex items-center gap-3">
            <div className="w-8 h-8 rounded bg-gradient-to-br from-accent-purple to-accent-pink flex items-center justify-center text-xs font-bold text-white shadow-lg shadow-purple-500/20">
              C
            </div>
            <h1 className="font-semibold tracking-tight">Clipper</h1>
          </div>
          <div className="text-xs text-text-muted">
            Gaming Shorts Studio
          </div>
        </header>
        <main className="flex-1 overflow-y-auto p-8">
          {view === 'library' ? (
            <ProjectLibrary onCreate={() => setView('create')} onIngest={() => setView('ingest')} />
          ) : view === 'create' ? (
            <CreateProject onBack={() => setView('library')} />
          ) : view === 'ingest' ? (
            <SourceIngestion onBack={() => setView('library')} />
          ) : view === 'queue' ? (
            <JobQueue onBack={() => setView('library')} onJobSelect={(id) => {
              setJobId(id);
              setView('job-detail');
            }} />
          ) : (
            <JobDetail jobId={jobId || ''} onBack={() => setView('queue')} />
          )}
        </main>
      </div>
    </div>
  );
}
