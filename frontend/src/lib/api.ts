import { invoke } from '@tauri-apps/api/core';

export interface JobSummary {
  id: string;
  project_id: string;
  job_type: string;
  status: string;
  progress: number;
  created_at: string;
  updated_at: string;
  error: string | null;
  cancellation_requested: number;
}

export interface Job {
  id: string;
  project_id: string;
  job_type: string;
  status: string;
  progress: number;
  created_at: string;
  started_at: string | null;
  updated_at: string;
  completed_at: string | null;
  retry_count: number;
  max_retries: number;
  error: string | null;
  cancellation_requested: number;
  resource_requirements: string | null;
  input_payload: string | null;
  result_payload: string | null;
}

export interface CreateJobInput {
  project_id: string;
  job_type: string;
  max_retries?: number;
  payload?: Record<string, unknown>;
}

export interface CreateJobResult {
  job: JobSummary;
}

export interface CancelJobInput {
  job_id: string;
}

export interface CancelJobResult {
  job_id: string;
  cancelled: boolean;
}

export interface RetryJobInput {
  job_id: string;
}

export interface RetryJobResult {
  job_id: string;
  retried: boolean;
}

export async function listJobs(): Promise<JobSummary[]> {
  return invoke('list_jobs');
}

export async function getJob(id: string): Promise<Job | null> {
  return invoke('get_job', { id });
}

export async function createJob(input: CreateJobInput): Promise<CreateJobResult> {
  return invoke('create_job', { input });
}

export async function cancelJob(input: CancelJobInput): Promise<CancelJobResult> {
  return invoke('cancel_job', { input });
}

export async function retryJob(input: RetryJobInput): Promise<RetryJobResult> {
  return invoke('retry_job', { input });
}
