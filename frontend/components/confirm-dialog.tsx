"use client";

import { useCallback, useRef, useState } from "react";
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@/components/ui/dialog";
import { Button } from "@/components/ui/button";
import { useLanguageStore } from "@/zustand/language-tranlator";

export interface ConfirmOptions {
    title?: string;
    message: string;
    confirmText?: string;
    cancelText?: string;
    /** true: nút xác nhận màu đỏ (hành động phá hủy) */
    destructive?: boolean;
    /** true: chỉ hiện nút đóng (dùng thay alert) */
    hideCancel?: boolean;
}

/**
 * Thay thế window.confirm / window.alert.
 * const { confirm, ConfirmDialog } = useConfirm();
 * if (!(await confirm({ message }))) return;
 * ... render <ConfirmDialog /> trong JSX.
 */
export function useConfirm() {
    const { language } = useLanguageStore();
    const [options, setOptions] = useState<ConfirmOptions | null>(null);
    const resolver = useRef<((value: boolean) => void) | null>(null);

    const confirm = useCallback((opts: ConfirmOptions) => {
        return new Promise<boolean>((resolve) => {
            resolver.current?.(false);
            resolver.current = resolve;
            setOptions(opts);
        });
    }, []);

    const close = useCallback((result: boolean) => {
        resolver.current?.(result);
        resolver.current = null;
        setOptions(null);
    }, []);

    const ConfirmDialog = useCallback(() => (
        <Dialog open={!!options} onOpenChange={(open) => { if (!open) close(false); }}>
            <DialogContent showCloseButton={false}>
                <DialogHeader>
                    <DialogTitle>
                        {options?.title ?? (language === "vi" ? "Xác nhận" : "Confirmation")}
                    </DialogTitle>
                    <DialogDescription className="whitespace-pre-line text-left">
                        {options?.message}
                    </DialogDescription>
                </DialogHeader>
                <DialogFooter>
                    {!options?.hideCancel && (
                        <Button variant="outline" onClick={() => close(false)}>
                            {options?.cancelText ?? (language === "vi" ? "Hủy" : "Cancel")}
                        </Button>
                    )}
                    <Button
                        autoFocus
                        variant={options?.destructive ? "destructive" : "default"}
                        onClick={() => close(true)}
                    >
                        {options?.confirmText ?? (options?.hideCancel ? (language === "vi" ? "Đóng" : "Close") : (language === "vi" ? "Đồng ý" : "Confirm"))}
                    </Button>
                </DialogFooter>
            </DialogContent>
        </Dialog>
    ), [options, close, language]);

    return { confirm, ConfirmDialog };
}
