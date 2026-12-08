import { useState, useEffect } from 'react';
import { cancelJob, retryJob, getJob, Job } from '../lib/api';

export function JobDetail({ jobId, onBack }: { jobId: string; onBack: () => void }) {
  const [job, setJob] = useState<Job | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [cancelling, setCancelling] = useState(false);
  const [retrying, setRetrying] = useState(false);

  useEffect(() => {
    loadJob();
    const interval = setInterval(loadJob, 2000);
    return () => clearInterval(interval);
  }, [jobId]);

  async function loadJob() {
    try {
      setLoading(true);
      const data: Job | null = await getJob(jobId);
      setJob(data);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }

  async function handleCancel() {
    setCancelling(true);
    try {
      await cancelJob({ job_id: jobId });
      await loadJob();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setCancelling(false);
    }
  }

  async function handleRetry() {
    setRetrying(true);
    try {
      await retryJob({ job_id: jobId });
      await loadJob();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setRetrying(false);
    }
  }

  if (loading) {
    return (
      <div className="flex flex-col items-center justify-center h-full">
        <div className="animate-spin rounded-full h-8 w-8 border-b-2 border-accent-purple"></div>
        <p className="mt-4 text-text-secondary">Loading job...</p>
      </div>
    );
  }

  if (error) {
    return (
      <div className="flex flex-col items-center justify-center h-full text-center px-6">
        <div className="w-12 h-12 rounded-full bg-elevated border border-border-subtle flex items-center justify-center mb-4">
          <span className="text-2xl">⚠</span>
        </div>
        <h3 className="text-lg font-semibold mb-2">Failed to load job</h3>
        <p className="text-text-secondary mb-6">{error}</p>
        <button
          onClick={onBack}
          className="px-4 py-2 border border-border-subtle rounded-lg text-sm hover:bg-elevated transition-colors"
        >
          Back to Library
        </button>
      </div>
    );
  }

  if (!job) {
    return (
      <div className="flex flex-col items-center justify-center h-full text-center px-6">
        <h3 className="text-lg font-semibold mb-2">Job not found</h3>
        <button
          onClick={onBack}
          className="px-4 py-2 border border-border-subtle rounded-lg text-sm hover:bg-elevated transition-colors"
        >
          Back to Library
        </button>
      </div>
    );
  }

  const statusStyles: Record<string, string> = {
    queued: 'text-text-muted',
    running: 'text-accent-purple',
    completed: 'text-green-400',
    failed: 'text-red-400',
    cancelled: 'text-text-secondary',
  };
  const statusClass = statusStyles[job.status] || 'text-text-muted';

  return (
    <div className="max-w-2xl mx-auto space-y-6">
      <div className="flex items-center justify-between">
        <button
          onClick={onBack}
          className="px-4 py-2 border border-border-subtle rounded-lg text-sm font-medium hover:bg-elevated transition-colors"
        >
          ← Back to Queue
        </button>
        <h1 className="text-2xl font-semibold">Job Details</h1>
      </div>

      <div className="bg-bg-panel border border-border-subtle rounded-xl p-6">
        <div className="mb-4">
          <h2 className="text-lg font-semibold">{job.job_type}</h2>
          <p className="text-sm text-text-muted">
            Project: {job.project_id} | ID: {job.id.slice(0, 8)}...
          </p>
        </div>

        <div className="grid grid-cols-2 gap-4 mb-6">
          <div className="bg-bg-dark border border-border-subtle rounded-lg p-4">
            <h3 className="text-xs font-semibold text-text-secondary mb-2 uppercase tracking-wider">
              Status
            </h3>
            <span className={`text-sm font-mono ${statusClass}`}>
              {job.status}
            </span>
            {job.cancellation_requested && (
              <span className="text-xs text-red-400 ml-1">(cancelling)</span>
            )}
          </div>
          <div className="bg-bg-dark border border-border-subtle rounded-lg p-4">
            <h3 className="text-xs font-semibold text-text-secondary mb-2 uppercase tracking-wider">
              Progress
            </h3>
            <div className="flex items-center">
              <span className="text-sm text-text-primary">{job.progress}%</span>
            </div>
          </div>
          <div className="bg-bg-dark border border-border-subtle rounded-lg p-4">
            <h3 className="text-xs font-semibold text-text-secondary mb-2 uppercase tracking-wider">
              Retries
            </h3>
            <span className="text-sm text-text-primary">
              {job.retry_count} / {job.max_retries}
            </span>
          </div>
          <div className="bg-bg-dark border border-border-subtle rounded-lg p-4">
            <h3 className="text-xs font-semibold text-text-secondary mb-2 uppercase tracking-wider">
              Created
            </h3>
            <span className="text-sm text-text-primary">
              {new Date(job.created_at).toLocaleString()}
            </span>
          </div>
        </div>

        {job.started_at && (
          <div className="bg-bg-dark border border-border-subtle rounded-lg p-4 mb-6">
            <h3 className="text-xs font-semibold text-text-secondary mb-2 uppercase tracking-wider">
              Started
            </h3>
            <span className="text-sm text-text-primary">
              {new Date(job.started_at!).toLocaleString()}
            </span>
          </div>
        )}

        {job.completed_at && (
          <div className="bg-bg-dark border border-border-subtle rounded-lg p-4 mb-6">
            <h3 className="text-xs font-semibold text-text-secondary mb-2 uppercase tracking-wider">
              Completed
            </h3>
            <span className="text-sm text-text-primary">
              {new Date(job.completed_at).toLocaleString()}
            </span>
          </div>
        )}

        {job.error && (
          <div className="bg-red-500/10 border border-red-500/30 rounded-lg p-4 mb-6">
            <h3 className="text-xs font-semibold text-red-400 mb-2 uppercase tracking-wider">
              Error
            </h3>
            <p className="text-sm text-red-400 font-mono">{job.error}</p>
          </div>
        )}

        <div className="flex justify-end gap-3">
          {job.status === 'queued' || job.status === 'running' ? (
            <button
              onClick={handleCancel}
              disabled={cancelling}
              className="px-4 py-2 bg-red-500/10 border border-red-500/30 rounded text-red-400 font-medium disabled:opacity-50 hover:bg-red-500/20 transition-colors"
            >
              {cancelling ? 'Cancelling...' : 'Cancel'}
            </button>
          ) : null}
          {job.status === 'failed' ? (
            <button
              onClick={handleRetry}
              disabled={retrying}
              className="px-4 py-2 bg-bg-dark border border-border-subtle rounded text-text-secondary font-medium disabled:opacity-50 hover:bg-elevated transition-colors"
            >
              {retrying ? 'Retrying...' : 'Retry'}
            </button>
          ) : null}
        </div>
      </div>
    </div>
  );
}
