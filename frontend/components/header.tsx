'use client';

import Link from 'next/link';
import React, { useEffect, useState } from 'react';
import * as DialogPrimitive from '@radix-ui/react-dialog';
import { Building2, Menu, X } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { usePathname } from 'next/navigation';
import LanguageSwitcher from './language-switcher';
import { NavLinks, findNavItem } from './nav-items';
import { useLanguageStore } from '@/zustand/language-tranlator';
import { useTaiKhoanStore } from '@/zustand/taikhoan-store';
import ProfileIconMenu from '@/module/QuanLyTaiKhoan/components/profile-icon-menu';
import { isAuthenticated } from '@/module/QuanLyTaiKhoan/api/api-quan-ly-tai-khoan';

export function Header() {
    const [isMounted, setIsMounted] = useState(false);
    const pathName = usePathname();
    const { taiKhoan, isHydrated, validateAndSyncAuth, hydrate } = useTaiKhoanStore();
    const { language } = useLanguageStore();
    const [open, setOpen] = useState(false);

    const current = findNavItem(pathName);
    const titleText = current
        ? (language === 'vi' ? current.vietnam_name : current.english_name)
        : 'SoTroOnline';

    // Check if user is authenticated (only after mounting to prevent hydration mismatch)
    const hasValidAuth = isMounted ? isAuthenticated() : false;
    const hasUserData = isMounted && !!taiKhoan && !!taiKhoan.email;
    const shouldShowUserMenu = hasValidAuth || hasUserData;

    useEffect(() => {
        setIsMounted(true);
    }, []);

    // Đồng bộ thuộc tính lang của trang với ngôn ngữ đang chọn
    useEffect(() => {
        document.documentElement.lang = language;
    }, [language]);

    // Đóng menu mobile khi đổi trang
    useEffect(() => {
        setOpen(false);
    }, [pathName]);

    useEffect(() => {
        if (!isMounted) return;
        if (!isHydrated) {
            hydrate();
            return;
        }
        validateAndSyncAuth();
    }, [pathName, validateAndSyncAuth, isHydrated, hydrate, isMounted]);

    if (!isMounted || !isHydrated) {
        return (
            <header className="h-16 border-b bg-white flex items-center px-4" aria-busy="true">
                <div className="flex items-center justify-between w-full">
                    <div className="animate-pulse bg-gray-300 h-6 w-32 rounded" />
                    <div className="flex items-center gap-4">
                        <LanguageSwitcher />
                        <div className="animate-pulse bg-gray-300 h-8 w-8 rounded-full" />
                    </div>
                </div>
            </header>
        );
    }

    return (
        <header className="bg-white py-4">
            <div className="px-4 lg:px-6 flex items-center justify-between">
                <DialogPrimitive.Root open={open} onOpenChange={setOpen}>
                    <DialogPrimitive.Trigger asChild>
                        <Button
                            variant="ghost"
                            size="icon"
                            className="lg:hidden"
                            aria-label={language === 'vi' ? 'Mở menu' : 'Open menu'}
                        >
                            <Menu className="h-6 w-6" aria-hidden="true" />
                        </Button>
                    </DialogPrimitive.Trigger>
                    <DialogPrimitive.Portal>
                        <DialogPrimitive.Overlay className="lg:hidden fixed inset-0 z-50 bg-black/60" />
                        <DialogPrimitive.Content
                            aria-describedby={undefined}
                            className="lg:hidden fixed left-0 top-0 z-50 h-screen w-64 flex flex-col bg-white border-r border-gray-200 shadow-lg focus:outline-none"
                        >
                            <div className="flex items-center gap-2 px-6 py-4 border-b border-gray-200">
                                <Building2 className="h-8 w-8 text-blue-600" aria-hidden="true" />
                                <DialogPrimitive.Title className="text-xl font-bold text-gray-900">
                                    SoTroOnline
                                </DialogPrimitive.Title>
                                <DialogPrimitive.Close
                                    className="ml-auto rounded p-1 text-gray-500 hover:text-gray-900 focus-visible:ring-2 focus-visible:ring-blue-500"
                                    aria-label={language === 'vi' ? 'Đóng menu' : 'Close menu'}
                                >
                                    <X className="h-5 w-5" aria-hidden="true" />
                                </DialogPrimitive.Close>
                            </div>
                            <NavLinks onNavigate={() => setOpen(false)} />
                        </DialogPrimitive.Content>
                    </DialogPrimitive.Portal>
                </DialogPrimitive.Root>

                <h2 className="text-lg font-semibold text-gray-900">{titleText}</h2>

                <div className="flex items-center gap-2">
                    {shouldShowUserMenu ? (
                        <ProfileIconMenu />
                    ) : (
                        <Button asChild className="bg-blue-500 text-white hover:bg-blue-600">
                            <Link href="/login-page">
                                {language === 'vi' ? 'Đăng nhập' : 'Sign in'}
                            </Link>
                        </Button>
                    )}
                    <LanguageSwitcher />
                </div>
            </div>
        </header>
    );
}
