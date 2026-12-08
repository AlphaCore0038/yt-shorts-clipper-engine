import { useState, useEffect } from 'react';
import { invoke } from '@tauri-apps/api/core';

interface ProjectSummary {
  id: string;
  name: string;
  description: string | null;
  created_at: string;
  updated_at: string;
  source_path: string | null;
  source_duration: number | null;
  source_width: number | null;
  source_height: number | null;
  source_fps: number | null;
  source_codec: string | null;
  rights_confirmed: boolean;
}

interface ProbeResult {
  path: string;
  duration: number | null;
  width: number | null;
  height: number | null;
  fps: number | null;
  has_video: boolean;
  has_audio: boolean;
  video_codec: string | null;
  audio_codec: string | null;
  format: {
    duration: number | null;
    size: number | null;
    bit_rate: number | null;
    format_name: string;
  };
  streams: Array<{
    index: number;
    codec_type: string;
    codec_name: string;
    width: number | null;
    height: number | null;
    sample_rate: string | null;
    channels: number | null;
  }>;
}

interface ValidationResult {
  path: string;
  valid: boolean;
  errors: string[];
  warnings: string[];
}

interface AssociateSourceResult {
  project: ProjectSummary;
  probe: ProbeResult;
}

export function SourceIngestion({ onBack }: { onBack: () => void }) {
  const [projects, setProjects] = useState<ProjectSummary[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [sourcePath, setSourcePath] = useState('');
  const [probeResult, setProbeResult] = useState<ProbeResult | null>(null);
  const [validationResult, setValidationResult] = useState<ValidationResult | null>(null);
  const [associating, setAssociating] = useState(false);
  const [assocError, setAssocError] = useState<string | null>(null);
  const [selectedProjectId, setSelectedProjectId] = useState<string | null>(null);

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

  async function handlePathChange(e: React.ChangeEvent<HTMLInputElement>) {
    const path = e.target.value.trim();
    setSourcePath(path);
    setProbeResult(null);
    setValidationResult(null);
    setAssocError(null);

    if (!path) return;

    try {
      const probe: ProbeResult = await invoke('probe_media', { path });
      setProbeResult(probe);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }

    try {
      const validation: ValidationResult = await invoke('validate_media', { path });
      setValidationResult(validation);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  }

  async function handleAssociate() {
    if (!sourcePath || !selectedProjectId) return;
    setAssociating(true);
    setAssocError(null);
    try {
      const result: AssociateSourceResult = await invoke('associate_source', {
        input: { project_id: selectedProjectId, path: sourcePath },
      });
      setProjects(prev =>
        prev.map((p) => (p.id === result.project.id ? result.project : p))
      );
      setSourcePath('');
      setProbeResult(null);
      setValidationResult(null);
      setSelectedProjectId(null);
    } catch (err) {
      setAssocError(err instanceof Error ? err.message : String(err));
    } finally {
      setAssociating(false);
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

  return (
    <div className="space-y-6">
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-2xl font-semibold">Source Ingestion</h1>
          <p className="text-text-muted">
            Add local video files to your projects. Clipper will probe the media
            and extract metadata for review.
          </p>
        </div>
        <button
          onClick={onBack}
          className="px-4 py-2 bg-bg-panel border border-border-subtle rounded-lg text-sm font-medium hover:bg-elevated transition-colors"
        >
          ← Back to Library
        </button>
      </div>

      <div className="bg-bg-panel border border-border-subtle rounded-xl p-6">
        <div className="mb-4">
          <label className="block text-sm font-medium text-text-secondary mb-2">
            Select Project
          </label>
          <select
            value={selectedProjectId || ""}
            onChange={(e) => setSelectedProjectId(e.target.value || null)}
            className="w-full px-4 py-3 bg-bg-dark border border-border-subtle rounded-lg text-text-primary focus:border-accent-purple focus:outline-none transition-colors"
          >
            <option value="">-- Select a project --</option>
            {projects.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name}
                {p.source_path ? " (source already set)" : ""}
              </option>
            ))}
          </select>
        </div>

        <div className="mb-4">
          <label className="block text-sm font-medium text-text-secondary mb-2">
            Video File Path
          </label>
          <input
            type="text"
            value={sourcePath}
            onChange={handlePathChange}
            placeholder="e.g. C:\Users\Videos\recording.mp4"
            className="w-full px-4 py-3 bg-bg-dark border border-border-subtle rounded-lg text-text-primary focus:border-accent-purple focus:outline-none transition-colors font-mono text-sm"
          />
          <p className="text-xs text-text-muted mt-1">
            Supported: MP4, MKV, MOV, AVI, WebM, M4V
          </p>
        </div>

        {probeResult && (
          <div className="mt-4 p-4 bg-bg-dark border border-border-subtle rounded-lg">
            <h3 className="text-sm font-semibold text-text-secondary mb-2 uppercase tracking-wider">
              Probe Results
            </h3>
            <div className="grid grid-cols-2 gap-4 text-sm">
              <div>
                <span className="text-text-muted block">Duration</span>
                <span className="text-text-primary">
                  {probeResult.duration ? probeResult.duration.toFixed(2) + "s" : "unknown"}
                </span>
              </div>
              <div>
                <span className="text-text-muted block">Resolution</span>
                <span className="text-text-primary">
                  {probeResult.width && probeResult.height
                    ? `${probeResult.width}×${probeResult.height}`
                    : "unknown"}
                </span>
              </div>
              <div>
                <span className="text-text-muted block">FPS</span>
                <span className="text-text-primary">
                  {probeResult.fps ? probeResult.fps.toFixed(2) : "unknown"}
                </span>
              </div>
              <div>
                <span className="text-text-muted block">Video Codec</span>
                <span className="text-text-primary">
                  {probeResult.video_codec || "unknown"}
                </span>
              </div>
              <div>
                <span className="text-text-muted block">Audio Codec</span>
                <span className="text-text-primary">
                  {probeResult.audio_codec || "none"}
                </span>
              </div>
              <div>
                <span className="text-text-muted block">Has Video</span>
                <span className="text-text-primary">
                  {probeResult.has_video ? "Yes" : "No"}
                </span>
              </div>
              <div>
                <span className="text-text-muted block">Has Audio</span>
                <span className="text-text-primary">
                  {probeResult.has_audio ? "Yes" : "No"}
                </span>
              </div>
            </div>
          </div>
        )}

        {validationResult && (
          <div className="mt-4 p-4 rounded-lg">
            {validationResult.valid ? (
              <div className="bg-green-500/10 border border-green-500/30 rounded-lg p-4">
                <h3 className="text-sm font-semibold text-green-400 mb-2">✓ Validation Passed</h3>
              </div>
            ) : (
              <div className="bg-red-500/10 border border-red-500/30 rounded-lg p-4">
                <h3 className="text-sm font-semibold text-red-400 mb-2">✗ Validation Failed</h3>
                <ul className="text-sm text-red-400 list-disc list-inside mb-2">
                  {validationResult.errors.map((e, i) => (
                    <li key={i}>{e}</li>
                  ))}
                </ul>
              </div>
            )}
            {validationResult.warnings.length > 0 && (
              <div className="mt-2 p-3 bg-yellow-500/10 border border-yellow-500/30 rounded-lg">
                <h4 className="text-xs font-semibold text-yellow-400 mb-1">Warnings</h4>
                <ul className="text-xs text-yellow-300 list-disc list-inside">
                  {validationResult.warnings.map((w, i) => (
                    <li key={i}>{w}</li>
                  ))}
                </ul>
              </div>
            )}
          </div>
        )}

        {assocError && (
          <div className="mt-4 p-4 bg-red-500/10 border border-red-500/30 rounded-lg text-sm text-red-400">
            {assocError}
          </div>
        )}

        <div className="mt-6 flex justify-end">
          <button
            onClick={handleAssociate}
            disabled={
              associating ||
              !sourcePath ||
              !selectedProjectId ||
              !validationResult?.valid
            }
            className="px-6 py-3 bg-accent-purple text-white rounded-lg font-medium disabled:opacity-50 hover:bg-purple-600 transition-colors"
          >
            {associating ? "Associating..." : "Associate Source with Project"}
          </button>
        </div>
      </div>

      <div className="bg-bg-panel border border-border-subtle rounded-xl p-6">
        <h2 className="text-lg font-semibold mb-4">Projects</h2>
        {projects.length === 0 ? (
          <div className="text-center py-8 text-text-secondary">
            No projects yet. Create one first, then return here to add source media.
          </div>
        ) : (
          <div className="overflow-x-auto">
            <table className="w-full text-left">
              <thead>
                <tr className="border-b border-border-subtle text-xs text-text-muted">
                  <th className="pb-3 font-medium">Name</th>
                  <th className="pb-3 font-medium">Source</th>
                  <th className="pb-3 font-medium">Resolution</th>
                  <th className="pb-3 font-medium">Duration</th>
                  <th className="pb-3 font-medium">Codec</th>
                  <th className="pb-3 font-medium">Rights</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-border-subtle">
                {projects.map((p) => (
                  <tr key={p.id} className="hover:bg-elevated transition-colors">
                    <td className="py-3 text-text-primary">{p.name}</td>
                    <td className="py-3">
                      {p.source_path ? (
                        <span className="text-text-secondary truncate max-w-xs block">
                          {p.source_path}
                        </span>
                      ) : (
                        <span className="text-text-muted">No source</span>
                      )}
                    </td>
                    <td className="py-3 text-text-secondary">
                      {p.source_width && p.source_height
                        ? `${p.source_width}×${p.source_height}`
                        : "—"}
                    </td>
                    <td className="py-3 text-text-secondary">
                      {p.source_duration ? p.source_duration.toFixed(2) + "s" : "—"}
                    </td>
                    <td className="py-3 text-text-secondary">
                      {p.source_codec || "—"}
                    </td>
                    <td className="py-3">
                      {p.rights_confirmed ? (
                        <span className="text-xs px-2 py-1 rounded bg-text-primary/10 text-text-primary">
                          Confirmed
                        </span>
                      ) : (
                        <span className="text-xs px-2 py-1 rounded bg-border-subtle/50 text-text-muted">
                          Pending
                        </span>
                      )}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </div>
    </div>
  );
}
