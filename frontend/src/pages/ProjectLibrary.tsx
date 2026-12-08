import { useState, useEffect } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { EmptyState } from '../components/EmptyState';

interface ProjectSummary {
  id: string;
  name: string;
  description: string | null;
  created_at: string;
  updated_at: string;
  source_path: string | null;
  rights_confirmed: boolean;
}

export function ProjectLibrary({ onCreate, onIngest }: { onCreate: () => void; onIngest: () => void }) {
  const [projects, setProjects] = useState<ProjectSummary[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    loadProjects();
  }, []);

  async function loadProjects() {
    try {
      setLoading(true);
      const data: ProjectSummary[] = await invoke('list_projects');
      setProjects(data);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }

  if (loading) {
    return (
      <div className="flex flex-col items-center justify-center h-full">
        <div className="animate-spin rounded-full h-8 w-8 border-b-2 border-accent-purple"></div>
        <p className="mt-4 text-text-secondary">Loading projects...</p>
      </div>
    );
  }

  if (error) {
    return (
      <div className="flex flex-col items-center justify-center h-full text-center px-6">
        <div className="w-12 h-12 rounded-full bg-elevated border border-border-subtle flex items-center justify-center mb-4">
          <span className="text-2xl">⚠</span>
        </div>
        <h3 className="text-lg font-semibold mb-2">Failed to load projects</h3>
        <p className="text-text-secondary mb-6">{error}</p>
        <button
          onClick={loadProjects}
          className="px-4 py-2 border border-border-subtle rounded-lg text-sm hover:bg-elevated transition-colors"
        >
          Try again
        </button>
      </div>
    );
  }

  if (projects.length === 0) {
    return <EmptyState onCreate={onCreate} />;
  }

  return (
    <div className="space-y-4">
      <div className="flex items-center justify-between">
        <div>
          <h2 className="text-lg font-semibold">Project Library</h2>
          <p className="text-text-muted">{projects.length} project{projects.length !== 1 ? 's' : ''}</p>
        </div>
        <button
          onClick={onIngest}
          className="px-4 py-2 bg-bg-panel border border-border-subtle rounded-lg text-sm font-medium hover:bg-elevated transition-colors"
        >
          Ingest Media
        </button>
      </div>
      <div className="grid gap-4">
        {projects.map((project) => {
          const badgeClass = project.rights_confirmed
            ? 'text-xs px-2 py-1 rounded bg-text-primary/10 text-text-primary'
            : 'text-xs px-2 py-1 rounded bg-border-subtle/50 text-text-muted';
          return (
            <div
              key={project.id}
              className="bg-bg-panel border border-border-subtle rounded-xl p-5 hover:bg-elevated transition-colors cursor-pointer group"
            >
              <div className="flex items-center justify-between mb-2">
                <h3 className="font-medium group-hover:text-accent-purple transition-colors">{project.name}</h3>
                <span className={badgeClass}>
                  {project.rights_confirmed ? 'Rights confirmed' : 'Rights pending'}
                </span>
              </div>
              {project.description && (
                <p className="text-sm text-text-secondary mb-3 line-clamp-2">{project.description}</p>
              )}
              <div className="flex items-center gap-3 text-xs text-text-muted">
                <span>{new Date(project.created_at).toLocaleDateString()}</span>
                <span className="w-px h-3 bg-border-subtle"></span>
                {project.source_path ? 'Source added' : 'No source'}
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
}