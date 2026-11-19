import Link from "next/link";

export default function NotFound() {
  return (
    <main className="flex min-h-dvh items-center justify-center p-6">
      <div className="card card-body max-w-[420px] text-center">
        <h1 className="text-[19px] font-bold">There is no page here</h1>
        <p className="mt-1.5 text-muted">The address may be mistyped, or the page may have moved.</p>
        <Link href="/" className="btn btn-primary mt-5">
          Go to today
        </Link>
      </div>
    </main>
  );
}
