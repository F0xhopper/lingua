import type { Metadata, Viewport } from "next";
import { EB_Garamond, Geist_Mono, Lora, Manrope } from "next/font/google";
import { readingScript } from "@/lib/reading";
import "./globals.css";

const manrope = Manrope({ variable: "--font-manrope", subsets: ["latin", "latin-ext"] });
const geistMono = Geist_Mono({ variable: "--font-geist-mono", subsets: ["latin"] });
const garamond = EB_Garamond({ variable: "--font-garamond", subsets: ["latin", "latin-ext"], style: ["normal", "italic"] });
// A second reading face the learner can choose under Settings.
const lora = Lora({ variable: "--font-lora", subsets: ["latin", "latin-ext"], display: "swap" });

export const metadata: Metadata = {
  title: { default: "Lingua", template: "%s · Lingua" },
  description: "A daily Latin reading tutor built on the Vulgate New Testament.",
  applicationName: "Lingua",
  appleWebApp: { capable: true, title: "Lingua", statusBarStyle: "black-translucent" },
  robots: { index: false, follow: false },
};

export const viewport: Viewport = {
  themeColor: [
    { media: "(prefers-color-scheme: dark)", color: "#060607" },
    { media: "(prefers-color-scheme: light)", color: "#f5f5f3" },
  ],
  width: "device-width",
  initialScale: 1,
  viewportFit: "cover",
};

// Applied before paint so a learner who chose the light theme never sees a dark flash.
const themeScript = `try{var t=localStorage.getItem("lingua-theme");if(t==="light"||t==="dark")document.documentElement.dataset.theme=t}catch(e){}`;

export default function RootLayout({ children }: LayoutProps<"/">) {
  return (
    <html lang="en" className={`${manrope.variable} ${geistMono.variable} ${garamond.variable} ${lora.variable} antialiased`} suppressHydrationWarning>
      <head>
        <script dangerouslySetInnerHTML={{ __html: `${themeScript};${readingScript}` }} />
      </head>
      <body>{children}</body>
    </html>
  );
}
