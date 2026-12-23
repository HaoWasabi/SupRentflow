"use client";

import { useEffect, useState } from 'react';
import { useRouter } from 'next/navigation';
import { useTaiKhoanStore } from '@/zustand/taikhoan-store';
import { isAuthenticated } from '@/module/QuanLyTaiKhoan/api/api-quan-ly-tai-khoan';

export const useAuthGuard = (redirectTo: string = '/login-page') => {
    const router = useRouter();
    const { taiKhoan, isHydrated, clearTaiKhoan, validateAndSyncAuth, hydrate } = useTaiKhoanStore();
    const [isMounted, setIsMounted] = useState(false);

    useEffect(() => {
        setIsMounted(true);
    }, []);

    useEffect(() => {
        if (!isHydrated) {
            hydrate();
            return;
        }
        validateAndSyncAuth();
    }, [isHydrated, hydrate, validateAndSyncAuth]);

    const ready = isMounted && isHydrated;
    const currentlyAuthenticated = ready ? (isAuthenticated() && !!taiKhoan) : false;

    useEffect(() => {
        if (!ready || currentlyAuthenticated) return;
        clearTaiKhoan();
        router.replace(redirectTo);
    }, [ready, currentlyAuthenticated, clearTaiKhoan, router, redirectTo]);

    return {
        isAuthenticated: currentlyAuthenticated,
        user: taiKhoan,
        isLoading: !ready,
    };
};
