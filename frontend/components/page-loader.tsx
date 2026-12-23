"use client";

import { Loader2 } from "lucide-react";
import { useLanguageStore } from "@/zustand/language-tranlator";

export default function PageLoader() {
    const { language } = useLanguageStore();
    const text = language === "vi" ? "Đang tải..." : "Loading...";
    return (
        <div className="min-h-screen flex items-center justify-center" role="status" aria-live="polite">
            <div className="flex items-center gap-2 text-lg text-gray-600">
                <Loader2 className="h-5 w-5 animate-spin" aria-hidden="true" />
                <span>{text}</span>
            </div>
        </div>
    );
}
