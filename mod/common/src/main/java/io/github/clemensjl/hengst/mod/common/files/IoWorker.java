package io.github.clemensjl.hengst.mod.common.files;

import java.util.concurrent.ArrayBlockingQueue;
import java.util.concurrent.RejectedExecutionException;
import java.util.concurrent.ThreadPoolExecutor;
import java.util.concurrent.TimeUnit;

/**
 * The mod's one file thread (M8, spec 8 rule 7): reading and writing waypoint files, listing and decoding screenshots.
 * Why a thread: these are file reads and PNG decoding that would stall the client tick or the frame. One daemon thread
 * named "Hengst IO", started on the first task, with a fixed queue of {@link #QUEUE} tasks; a full queue refuses the
 * task instead of blocking the caller. A task that throws stops nothing. Results go back to the client thread through
 * queues the client thread polls; the worker never touches game objects.
 */
public final class IoWorker {
    public static final int QUEUE = 64;

    private final boolean direct;
    private ThreadPoolExecutor pool;
    private boolean stopped;

    public IoWorker() {
        this(false);
    }

    private IoWorker(boolean direct) {
        this.direct = direct;
    }

    /** Runs every task at once on the caller (tests, and a stand-in where no thread may be started). */
    public static IoWorker direct() {
        return new IoWorker(true);
    }

    /** Queues a task; false if the queue is full or the worker stopped. Never blocks. */
    public synchronized boolean submit(Runnable task) {
        if (stopped) {
            return false;
        }
        if (direct) {
            run(task);
            return true;
        }
        if (pool == null) {
            pool = new ThreadPoolExecutor(1, 1, 0L, TimeUnit.MILLISECONDS, new ArrayBlockingQueue<Runnable>(QUEUE),
                    r -> {
                        Thread t = new Thread(r, "Hengst IO");
                        t.setDaemon(true);
                        t.setPriority(Thread.NORM_PRIORITY - 1);
                        return t;
                    });
        }
        try {
            pool.execute(() -> run(task));
            return true;
        } catch (RejectedExecutionException full) {
            return false;
        }
    }

    private static void run(Runnable task) {
        try {
            task.run();
        } catch (RuntimeException | LinkageError e) {
            // a task reports its own failures; an unexpected one must not end the thread or the caller
        }
    }

    /** Takes no new tasks and waits up to {@code millis} for the queued ones (pending saves). */
    public void shutdown(long millis) {
        ThreadPoolExecutor p;
        synchronized (this) {
            stopped = true;
            p = pool;
        }
        if (p != null) {
            p.shutdown();
            try {
                p.awaitTermination(millis, TimeUnit.MILLISECONDS);
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
            }
        }
    }
}
