import { useState, useEffect } from 'react';
import { listJobs, cancelJob, retryJob, JobSummary } from '../lib/api';

export function JobQueue({ onBack, onJobSelect }: { onBack: () => void; onJobSelect: (id: string) => void }) {
  const [jobs, setJobs] = useState<JobSummary[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [cancelling, setCancelling] = useState<string | null>(null);
  const [retrying, setRetrying] = useState<string | null>(null);

  useEffect(() => {
    loadJobs();
    const interval = setInterval(loadJobs, 2000);
    return () => clearInterval(interval);
  }, []);

  async function loadJobs() {
    try {
      setLoading(true);
      const data: JobSummary[] = await listJobs();
      setJobs(data);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }

  async function handleCancel(jobId: string) {
    setCancelling(jobId);
    try {
      await cancelJob({ job_id: jobId });
      await loadJobs();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setCancelling(null);
    }
  }

  async function handleRetry(jobId: string) {
    setRetrying(jobId);
    try {
      await retryJob({ job_id: jobId });
      await loadJobs();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setRetrying(null);
    }
  }

  if (loading) {
    return (
      <div className="flex flex-col items-center justify-center h-full">
        <div className="animate-spin rounded-full h-8 w-8 border-b-2 border-accent-purple"></div>
        <p className="mt-4 text-text-secondary">Loading jobs...</p>
      </div>
    );
  }

  if (error) {
    return (
      <div className="flex flex-col items-center justify-center h-full text-center px-6">
        <div className="w-12 h-12 rounded-full bg-elevated border border-border-subtle flex items-center justify-center mb-4">
          <span className="text-2xl">⚠</span>
        </div>
        <h3 className="text-lg font-semibold mb-2">Failed to load jobs</h3>
        <p className="text-text-secondary mb-6">{error}</p>
        <button
          onClick={loadJobs}
          className="px-4 py-2 border border-border-subtle rounded-lg text-sm hover:bg-elevated transition-colors"
        >
          Try again
        </button>
      </div>
    );
  }

  return (
    <div className="space-y-6">
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-2xl font-semibold">Processing Queue</h1>
          <p className="text-text-muted">
            Monitor and manage clip processing jobs.
          </p>
        </div>
        <button
          onClick={onBack}
          className="px-4 py-2 border border-border-subtle rounded-lg text-sm font-medium hover:bg-elevated transition-colors"
        >
          ← Back to Library
        </button>
      </div>

      {jobs.length === 0 ? (
        <div className="flex flex-col items-center justify-center h-full">
          <div className="w-20 h-20 rounded-full bg-elevated border border-border-subtle flex items-center justify-center mb-6">
            <span className="text-4xl">⭐</span>
          </div>
          <h2 className="text-xl font-semibold mb-2">No jobs yet</h2>
          <p className="text-text-secondary mb-8">
            Jobs will appear here when you add source media to a project.
          </p>
        </div>
      ) : (
        <div className="bg-bg-panel border border-border-subtle rounded-xl p-6">
          <div className="flex items-center justify-between mb-4">
            <h2 className="text-lg font-semibold">
              {jobs.length} job{jobs.length !== 1 ? 's' : ''}
            </h2>
          </div>
          <div className="overflow-x-auto">
            <table className="w-full text-left">
              <thead>
                <tr className="border-b border-border-subtle text-xs text-text-muted">
                  <th className="pb-3 font-medium">Job</th>
                  <th className="pb-3 font-medium">Type</th>
                  <th className="pb-3 font-medium">Status</th>
                  <th className="pb-3 font-medium">Progress</th>
                  <th className="pb-3 font-medium">Created</th>
                  <th className="pb-3 font-medium">Actions</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-border-subtle">
                {jobs.map((job) => {
                  const statusStyles: Record<string, string> = {
                    queued: 'text-text-muted',
                    running: 'text-accent-purple',
                    completed: 'text-green-400',
                    failed: 'text-red-400',
                    cancelled: 'text-text-secondary',
                  };
                  const statusClass = statusStyles[job.status] || 'text-text-muted';

                  return (
                    <tr key={job.id} className="hover:bg-elevated transition-colors cursor-pointer" onClick={() => onJobSelect(job.id)}>
                      <td className="py-3 text-text-primary font-mono text-xs">
                        {job.id.slice(0, 8)}...
                      </td>
                      <td className="py-3 text-text-secondary text-sm">
                        {job.job_type}
                      </td>
                      <td className="py-3">
                        <span className={`text-sm ${statusClass}`}>
                          {job.status}
                        </span>
                        {job.cancellation_requested && (
                          <span className="text-xs text-red-400 ml-1">
                            (cancelling)
                          </span>
                        )}
                      </td>
                      <td className="py-3 text-text-secondary">
                        {job.progress}%
                      </td>
                      <td className="py-3 text-text-muted text-sm">
                        {new Date(job.created_at).toLocaleString()}
                      </td>
                      <td className="py-3 flex gap-2">
                        {job.status === 'queued' || job.status === 'running' ? (
                          <button
                            onClick={(e) => {
                              e.stopPropagation();
                              handleCancel(job.id);
                            }}
                            disabled={cancelling === job.id}
                            className="px-3 py-1.5 text-xs bg-red-500/10 border border-red-500/30 rounded text-red-400 hover:bg-red-500/20 transition-colors disabled:opacity-50"
                          >
                            {cancelling === job.id ? 'Cancelling...' : 'Cancel'}
                          </button>
                        ) : null}
                        {job.status === 'failed' ? (
                          <button
                            onClick={(e) => {
                              e.stopPropagation();
                              handleRetry(job.id);
                            }}
                            disabled={retrying === job.id}
                            className="px-3 py-1.5 text-xs bg-bg-dark border border-border-subtle rounded text-text-secondary hover:bg-elevated transition-colors disabled:opacity-50"
                          >
                            {retrying === job.id ? 'Retrying...' : 'Retry'}
                          </button>
                        ) : null}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        </div>
      )}
    </div>
  );
}
