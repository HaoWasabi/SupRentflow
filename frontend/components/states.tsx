"use client";

import type { LucideIcon } from "lucide-react";
import { AlertTriangle, Inbox, RotateCw } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { cn } from "@/lib/utils";
import { useLanguageStore } from "@/zustand/language-tranlator";

/* Các trạng thái dùng chung cho danh sách: đang tải, lỗi, rỗng. */

interface LoadingGridProps {
    /** Số thẻ giữ chỗ */
    count?: number;
    className?: string;
    /** Dạng hiển thị: lưới thẻ hoặc danh sách hàng */
    variant?: "grid" | "list";
}

export function LoadingGrid({ count = 6, className, variant = "grid" }: LoadingGridProps) {
    const { language } = useLanguageStore();
    return (
        <div role="status" aria-live="polite" className={className}>
            <span className="sr-only">{language === "vi" ? "Đang tải dữ liệu..." : "Loading data..."}</span>
            <div
                className={cn(
                    variant === "grid"
                        ? "grid gap-6 grid-cols-1 md:grid-cols-2 xl:grid-cols-3"
                        : "space-y-3"
                )}
            >
                {Array.from({ length: count }).map((_, i) =>
                    variant === "grid" ? (
                        <div key={i} className="rounded-2xl border border-gray-100 bg-white p-6 space-y-4">
                            <div className="flex items-center gap-4">
                                <Skeleton className="h-12 w-12 rounded-xl" />
                                <div className="flex-1 space-y-2">
                                    <Skeleton className="h-4 w-2/3" />
                                    <Skeleton className="h-3 w-1/3" />
                                </div>
                            </div>
                            <Skeleton className="h-3 w-full" />
                            <Skeleton className="h-3 w-5/6" />
                            <Skeleton className="h-9 w-full" />
                        </div>
                    ) : (
                        <div key={i} className="flex items-center gap-4 rounded-lg border border-gray-100 bg-white p-4">
                            <Skeleton className="h-10 w-10 rounded-full" />
                            <div className="flex-1 space-y-2">
                                <Skeleton className="h-4 w-1/2" />
                                <Skeleton className="h-3 w-1/4" />
                            </div>
                        </div>
                    )
                )}
            </div>
        </div>
    );
}

interface ErrorStateProps {
    message?: string;
    onRetry?: () => void;
    className?: string;
}

export function ErrorState({ message, onRetry, className }: ErrorStateProps) {
    const { language } = useLanguageStore();
    return (
        <div role="alert" className={cn("flex flex-col items-center justify-center text-center py-12 px-4", className)}>
            <div className="mb-4 rounded-full bg-red-50 p-4">
                <AlertTriangle className="h-8 w-8 text-red-600" aria-hidden="true" />
            </div>
            <h3 className="text-lg font-semibold text-gray-900">
                {language === "vi" ? "Không tải được dữ liệu" : "Could not load data"}
            </h3>
            {message && <p className="mt-1 max-w-md text-sm text-gray-600">{message}</p>}
            {onRetry && (
                <Button type="button" variant="outline" className="mt-4" onClick={onRetry}>
                    <RotateCw className="h-4 w-4" aria-hidden="true" />
                    {language === "vi" ? "Thử lại" : "Try again"}
                </Button>
            )}
        </div>
    );
}

interface EmptyStateProps {
    icon?: LucideIcon;
    title: string;
    description?: string;
    /** Nút hành động, ví dụ "Thêm phòng" hoặc "Xóa bộ lọc" */
    action?: React.ReactNode;
    className?: string;
}

export function EmptyState({ icon: Icon = Inbox, title, description, action, className }: EmptyStateProps) {
    return (
        <div className={cn("flex flex-col items-center justify-center text-center py-12 px-4", className)}>
            <div className="mb-4 rounded-full bg-gray-100 p-4">
                <Icon className="h-8 w-8 text-gray-500" aria-hidden="true" />
            </div>
            <h3 className="text-lg font-semibold text-gray-900">{title}</h3>
            {description && <p className="mt-1 max-w-md text-sm text-gray-600">{description}</p>}
            {action && <div className="mt-4">{action}</div>}
        </div>
    );
}
