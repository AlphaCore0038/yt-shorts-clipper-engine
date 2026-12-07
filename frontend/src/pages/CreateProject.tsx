import { useState } from 'react';
import { invoke } from '@tauri-apps/api/core';

export function CreateProject({ onBack }: { onBack: () => void }) {
  const [name, setName] = useState('');
  const [description, setDescription] = useState('');
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [success, setSuccess] = useState(false);

  async function handleSubmit(e: React.FormEvent) {
    e.preventDefault();
    setError(null);
    setSubmitting(true);
    try {
      await invoke('create_project', {
        input: { name, description: description || null },
      });
      setSuccess(true);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setSubmitting(false);
    }
  }

  if (success) {
    return (
      <div className="flex flex-col items-center justify-center h-full text-center px-6">
        <div className="w-16 h-16 rounded-full bg-bg-panel border border-accent-purple/30 flex items-center justify-center mb-6">
          <span className="text-4xl">✓</span>
        </div>
        <h2 className="text-xl font-semibold mb-2">Project created</h2>
        <p className="text-text-secondary mb-8">Your project is ready. Add source media to begin.</p>
        <button
          onClick={onBack}
          className="px-6 py-3 border border-border-subtle rounded-lg font-medium hover:bg-elevated transition-colors"
        >
          Back to Library
        </button>
      </div>
    );
  }

  return (
    <div className="max-w-2xl mx-auto">
      <div className="flex items-center gap-3 mb-6">
        <button
          onClick={onBack}
          className="p-2 hover:bg-elevated rounded-lg text-text-secondary transition-colors"
        >
          ←
        </button>
        <h1 className="text-xl font-semibold">New Project</h1>
      </div>

      <div className="bg-bg-panel border border-border-subtle rounded-xl p-6">
        <form onSubmit={handleSubmit} className="space-y-5">
          <div>
            <label className="block text-sm font-medium text-text-secondary mb-2">Project name</label>
            <input
              type="text"
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="e.g. Elden Ring Boss Fight"
              className="w-full px-4 py-3 bg-bg-dark border border-border-subtle rounded-lg text-text-primary focus:border-accent-purple focus:outline-none transition-colors"
            />
            <p className="text-xs text-text-muted mt-1">A descriptive name for your project.</p>
          </div>

          <div>
            <label className="block text-sm font-medium text-text-secondary mb-2">Description (optional)</label>
            <textarea
              value={description}
              onChange={(e) => setDescription(e.target.value)}
              placeholder="Notes about this recording..."
              rows={3}
              className="w-full px-4 py-3 bg-bg-dark border border-border-subtle rounded-lg text-text-primary focus:border-accent-purple focus:outline-none transition-colors"
            />
          </div>

          {error && (
            <div className="px-4 py-3 bg-red-500/10 border border-red-500/30 rounded-lg text-sm text-red-400">
              {error}
            </div>
          )}

          <div className="flex justify-end gap-3 pt-4">
            <button
              type="button"
              onClick={onBack}
              disabled={submitting}
              className="px-6 py-3 border border-border-subtle rounded-lg font-medium disabled:opacity-50 hover:bg-elevated transition-colors"
            >
              Cancel
            </button>
            <button
              type="submit"
              disabled={submitting || !name.trim()}
              className="px-6 py-3 bg-accent-purple text-white rounded-lg font-medium disabled:opacity-50 hover:bg-purple-600 transition-colors"
            >
              {submitting ? 'Creating...' : 'Create Project'}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}