"use client";

import { useEffect } from "react";

export default function ErrorPage({ error, reset }: { error: Error & { digest?: string }; reset: () => void }) {
  useEffect(() => {
    console.error(error);
  }, [error]);
  return (
    <main className="flex min-h-dvh items-center justify-center p-6">
      <div className="card card-body max-w-[420px] text-center" role="alert">
        <h1 className="text-[19px] font-bold">Something went wrong</h1>
        <p className="mt-1.5 text-muted">The page hit a problem it could not recover from. Your progress is saved on the server.</p>
        <button className="btn btn-primary mt-5" onClick={reset}>
          Try again
        </button>
      </div>
    </main>
  );
}
