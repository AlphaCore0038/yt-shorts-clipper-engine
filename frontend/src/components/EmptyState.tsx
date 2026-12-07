export function EmptyState({ onCreate }: { onCreate: () => void }) {
  return (
    <div className="flex flex-col items-center justify-center h-full text-center px-12">
      <div className="w-20 h-20 rounded-full bg-elevated border border-border-subtle flex items-center justify-center mb-6">
        <span className="text-4xl">★</span>
      </div>
      <h2 className="text-xl font-semibold mb-2">No projects yet</h2>
      <p className="text-text-secondary mb-8 max-w-sm">
        Start by creating a new project. Add your gaming recordings or VODs,
        and Clipper will help you turn them into captioned YouTube Shorts.
      </p>
      <button
        onClick={onCreate}
        className="px-6 py-3 bg-accent-purple text-white rounded-lg font-medium hover:bg-purple-600 transition-colors flex items-center gap-2"
      >
        <span>✐</span> Create Project
      </button>
    </div>
  );
}