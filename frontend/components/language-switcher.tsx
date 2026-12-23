"use client";

import { useLanguageStore } from "@/zustand/language-tranlator";
import { Languages } from "lucide-react";
import { Button } from "./ui/button";

export default function LanguageSwitcher() {
  const { language, toggleLanguage } = useLanguageStore();
  const label = language === "vi" ? "Chuyển sang tiếng Anh" : "Switch to Vietnamese";

  return (
    <Button
      type="button"
      onClick={() => toggleLanguage()}
      variant="ghost"
      size="sm"
      aria-label={label}
      title={label}
    >
      <Languages className="w-5 h-5" aria-hidden="true" />
      <span className="text-xs font-semibold uppercase" aria-hidden="true">{language}</span>
    </Button>
  );
}
