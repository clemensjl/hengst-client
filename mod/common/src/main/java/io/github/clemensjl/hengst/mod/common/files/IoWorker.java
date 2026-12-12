package io.github.clemensjl.hengst.mod.common.files;

import java.util.concurrent.ArrayBlockingQueue;
import java.util.concurrent.RejectedExecutionException;
import java.util.concurrent.ThreadPoolExecutor;
import java.util.concurrent.TimeUnit;

/**
 * The mod's one file thread (M8, spec 8 rule 7): reading and writing waypoint files, listing and decoding screenshots.
 * Why a thread: these are file reads and PNG decoding that would stall the client tick or the frame. One daemon thread
 * named "Hengst IO", started on the first task, with a fixed queue of {@link #QUEUE} tasks; a full queue refuses the
 * task instead of blocking the caller. Bulk work (decoding) may hold at most {@link #BULK} places and is dropped first
 * ({@link #dropBulk}, and on {@link #shutdown}), so a save always finds room. A task that throws stops nothing. Results go back to the client thread through
 * queues the client thread polls; the worker never touches game objects.
 */
public final class IoWorker {
    public static final int QUEUE = 64;
    /** The share of the queue bulk work may hold (waiting or running). */
    public static final int BULK = 8;

    private final boolean direct;
    private ThreadPoolExecutor pool;
    private boolean stopped;
    private int bulk;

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
        return enqueue(() -> run(task));
    }

    private synchronized boolean enqueue(Runnable job) {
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
            pool.execute(job);
            return true;
        } catch (RejectedExecutionException full) {
            return false;
        }
    }

    /**
     * Queues bulk work (decoding screenshots): at most {@link #BULK} such tasks wait or run at once, so saves and loads
     * always find the rest of the queue. False if that share or the queue is full, or the worker stopped. Never blocks.
     */
    public synchronized boolean submitBulk(Runnable task) {
        if (stopped || bulk >= BULK) {
            return false;
        }
        if (direct) {
            run(task);
            return true;
        }
        bulk++;
        if (!enqueue(new Bulk(task))) {
            bulk--;
            return false;
        }
        return true;
    }

    /** Drops every bulk task that has not started yet (a page turned, the gallery closed, a save comes first). */
    public void dropBulk() {
        ThreadPoolExecutor p;
        synchronized (this) {
            p = pool;
        }
        if (p == null) {
            return;
        }
        for (Runnable r : p.getQueue().toArray(new Runnable[0])) {
            if (r instanceof Bulk && p.getQueue().remove(r)) {
                bulkDone();
            }
        }
    }

    private synchronized void bulkDone() {
        bulk--;
    }

    /** A bulk task as the pool queues it, so {@link #dropBulk} can find it. */
    private final class Bulk implements Runnable {
        private final Runnable task;

        Bulk(Runnable task) {
            this.task = task;
        }

        @Override
        public void run() {
            try {
                IoWorker.run(task);
            } finally {
                bulkDone();
            }
        }
    }

    private static void run(Runnable task) {
        try {
            task.run();
        } catch (RuntimeException | LinkageError e) {
            // a task reports its own failures; an unexpected one must not end the thread or the caller
        }
    }

    /**
     * Takes no new tasks, drops the bulk work that has not started, and waits up to {@code millis} for the rest (pending
     * saves).
     */
    public void shutdown(long millis) {
        ThreadPoolExecutor p;
        synchronized (this) {
            stopped = true;
            p = pool;
        }
        dropBulk();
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
